//! Small command line helper around the RCON CoDMW protocol core.
//!
//!   rcon-codmw-cli <host:port>                       query info, players and rules
//!   rcon-codmw-cli <host:port:queryport>             same for a GameSpy 2 server
//!   rcon-codmw-cli <host:port> <rcon-password> <cmd> run an RCON command
//!   rcon-codmw-cli <host:port> - <cmd>               same, password from $RCON_CODMW_RCON_PASSWORD
//!                                                  (an argument is visible to others in `ps`)

use std::process::ExitCode;
use std::time::Duration;

use rcon_codmw::a2s;
use rcon_codmw::address::ServerAddress;
use rcon_codmw::clean_terminal_text as clean;
use rcon_codmw::query::quake;
use rcon_codmw::rcon::{GoldSrcRcon, QuakeRcon, RconClient, RconKind};

const TIMEOUT: Duration = Duration::from_secs(3);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(address) = args.first().and_then(|a| ServerAddress::parse(a)) else {
        eprintln!(
            "usage: rcon-codmw-cli <host:port[:queryport]> [rcon-password|- command...]\n\
             (with -, the RCON password comes from $RCON_CODMW_RCON_PASSWORD)"
        );
        return ExitCode::from(2);
    };
    let gamespy = address.query_port.is_some();
    let addr = match address.query_address() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("cannot resolve {address}: {e}");
            return ExitCode::FAILURE;
        }
    };

    if args.len() >= 3 {
        let command = args[2..].join(" ");
        let password = if args[1] == "-" {
            std::env::var("RCON_CODMW_RCON_PASSWORD").unwrap_or_default()
        } else {
            args[1].clone()
        };
        // GoldSrc (Half-Life 1) and Quake engine servers use UDP RCON.
        let kind = match a2s::query_info(addr, TIMEOUT) {
            Ok((i, _)) if i.goldsrc => RconKind::GoldSrc,
            Ok(_) => RconKind::Source,
            Err(_)
                if quake::query_quake3(addr, TIMEOUT, false).is_ok()
                    || quake::query_quake(addr, TIMEOUT).is_ok() =>
            {
                RconKind::Quake
            }
            Err(_) => RconKind::Source,
        };
        let result = match kind {
            RconKind::Source => {
                RconClient::connect(addr, &password, TIMEOUT).and_then(|mut c| c.exec(&command))
            }
            RconKind::GoldSrc => {
                GoldSrcRcon::connect(addr, &password, TIMEOUT).and_then(|mut c| c.exec(&command))
            }
            RconKind::Quake => {
                QuakeRcon::connect(addr, &password, TIMEOUT).and_then(|mut c| c.exec(&command))
            }
        };
        return match result {
            Ok(out) => {
                // Server text must not reach the terminal as escape sequences.
                let lines: Vec<String> = out
                    .split('\n')
                    .map(|line| clean(line.trim_end_matches('\r')))
                    .collect();
                print!("{}", lines.join("\n"));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("rcon: {}", clean(&e.to_string()));
                ExitCode::FAILURE
            }
        };
    }

    let info = if gamespy {
        rcon_codmw::gamespy2::query_info(addr, TIMEOUT).map(|(i, m)| (i, m.rtt))
    } else {
        a2s::query_info(addr, TIMEOUT)
    };
    match info {
        Ok((info, ping)) => {
            println!(
                "{} ({}) ping {} ms",
                clean(&info.name),
                address,
                ping.as_millis()
            );
            println!(
                "  game    {} [{}], appid {}{}",
                clean(&info.game),
                clean(&info.folder),
                info.app_id,
                if info.goldsrc { " (GoldSrc)" } else { "" }
            );
            println!("  map     {}", clean(&info.map));
            println!(
                "  players {}/{} ({} bots)",
                info.players, info.max_players, info.bots
            );
            println!(
                "  version {} {} {} vac={} pw={}",
                clean(&info.version),
                info.os_name(),
                info.server_type_name(),
                info.vac,
                info.passworded
            );
            if let Some(k) = &info.keywords {
                println!("  tags    {}", clean(k));
            }
        }
        Err(e) => {
            eprintln!("info: {}", clean(&e.to_string()));
            return ExitCode::FAILURE;
        }
    }
    let players = if gamespy {
        rcon_codmw::gamespy2::query_players(addr, TIMEOUT).map(|(p, _)| p)
    } else {
        a2s::query_players(addr, TIMEOUT)
    };
    match players {
        Ok(players) => {
            println!("players ({}):", players.len());
            for p in players {
                println!(
                    "  {:<32} {:>5} {:>8.0}s",
                    clean(&p.name),
                    p.score,
                    p.duration
                );
            }
        }
        Err(e) => eprintln!("players: {}", clean(&e.to_string())),
    }
    let rules = if gamespy {
        rcon_codmw::gamespy2::query_rules(addr, TIMEOUT).map(|(r, _)| r)
    } else {
        a2s::query_rules(addr, TIMEOUT)
    };
    match rules {
        Ok(rules) => {
            println!("rules ({}):", rules.len());
            for r in rules.iter().take(15) {
                println!("  {} = {}", clean(&r.key), clean(&r.value));
            }
            if rules.len() > 15 {
                println!("  ...");
            }
        }
        Err(e) => eprintln!("rules: {}", clean(&e.to_string())),
    }
    ExitCode::SUCCESS
}
