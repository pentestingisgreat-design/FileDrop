use std::path::PathBuf;
use std::process::ExitCode;

use mvfile::config::Config;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config: Option<PathBuf> = None;
    let mut check_config = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                mvfile::app::print_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("mvFile {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--check-config" => check_config = true,
            "--config" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("mvfile: --config requires a path");
                    return ExitCode::FAILURE;
                };
                config = Some(PathBuf::from(value));
            }
            other => {
                eprintln!("mvfile: unknown argument '{other}' (try --help)");
                return ExitCode::FAILURE;
            }
        }
        index += 1;
    }

    // A rename must not cost an existing installation its identity, pairing or
    // history. Move pre-rename directories into place before anything reads them.
    if mvfile::storage::migrate_legacy_dirs() {
        eprintln!("mvfile: moved existing configuration and history to the mvFile directories");
    }

    if check_config {
        let path = config.unwrap_or_else(Config::default_path);
        match Config::load_or_create(&path) {
            Ok(cfg) => match cfg.validate() {
                Ok(()) => {
                    println!("Configuration is valid: {}", path.display());
                    println!("  downloads_dir : {}", cfg.downloads_dir.display());
                    println!("  receive_dir   : {}", cfg.receive_dir.display());
                    println!("  listen_port   : {}", cfg.listen_port);
                    println!("  discovery_port: {}", cfg.discovery_port);
                    println!("  lan_addresses :");
                    let lan = mvfile::network::interfaces::usable_lan();
                    if lan.is_empty() {
                        println!("                  none (receiver will listen on 127.0.0.1 only)");
                    }
                    for iface in &lan {
                        println!(
                            "                  {} · {} · {}",
                            iface.name,
                            iface.ip,
                            if iface.has_gateway {
                                "default route"
                            } else {
                                "no gateway"
                            }
                        );
                    }
                    if let Some(primary) = lan.first() {
                        println!("  advertised    : {}:{}", primary.ip, cfg.listen_port);
                    }
                    if cfg.tailscale_enabled {
                        let tailnet = mvfile::network::tailscale::detect();
                        println!("  tailscale     : {}", tailnet.summary());
                        for ip in &tailnet.self_ips {
                            println!("                  {ip}");
                        }
                    } else {
                        println!("  tailscale     : disabled in configuration");
                    }
                    return ExitCode::SUCCESS;
                }
                Err(err) => {
                    eprintln!("mvfile: invalid configuration: {err}");
                    return ExitCode::FAILURE;
                }
            },
            Err(err) => {
                eprintln!("mvfile: cannot load configuration: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    match mvfile::app::run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("mvfile: {err}");
            ExitCode::FAILURE
        }
    }
}
