use std::path::PathBuf;
use std::process::ExitCode;

use filedrop::config::Config;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config: Option<PathBuf> = None;
    let mut check_config = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                filedrop::app::print_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("FileDrop {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--check-config" => check_config = true,
            "--config" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("filedrop: --config requires a path");
                    return ExitCode::FAILURE;
                };
                config = Some(PathBuf::from(value));
            }
            other => {
                eprintln!("filedrop: unknown argument '{other}' (try --help)");
                return ExitCode::FAILURE;
            }
        }
        index += 1;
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
                    let lan = filedrop::network::interfaces::usable_lan();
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
                        let tailnet = filedrop::network::tailscale::detect();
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
                    eprintln!("filedrop: invalid configuration: {err}");
                    return ExitCode::FAILURE;
                }
            },
            Err(err) => {
                eprintln!("filedrop: cannot load configuration: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    match filedrop::app::run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("filedrop: {err}");
            ExitCode::FAILURE
        }
    }
}
