// Some helper APIs and fields are kept for planned features (see ROADMAP.md).
#![allow(dead_code)]

mod app;
mod config;
mod input;
mod menu;
mod s3;
mod secrets;
mod session;
mod sftp;
mod ssh;
mod term;
mod theme;
mod tools;
mod tunnel;
mod ui;
mod util;

use clap::Parser;

/// Termect — an all-in-one terminal workspace for Linux, in the terminal.
#[derive(Parser, Debug)]
#[command(name = "termect", version, about, long_about = None)]
struct Cli {
    /// Internal: act as SSH_ASKPASS and print TERMECT_ASKPASS_SECRET.
    #[arg(long, hide = true)]
    askpass: bool,

    /// Open an SSH quick-connect target (user@host[:port]).
    #[arg(short = 's', long = "ssh", value_name = "TARGET")]
    ssh: Option<String>,

    /// Working directory for the initial local tab.
    #[arg(long, value_name = "DIR")]
    cwd: Option<String>,

    /// Internal: send a Wake-on-LAN magic packet and exit.
    #[arg(long, hide = true, num_args = 1..=2, value_names = ["MAC", "BROADCAST"])]
    wol: Vec<String>,
}

fn main() {
    let cli = Cli::parse();

    if cli.askpass {
        let secret = std::env::var("TERMECT_ASKPASS_SECRET").unwrap_or_default();
        println!("{secret}");
        return;
    }

    if !cli.wol.is_empty() {
        let mac = &cli.wol[0];
        let bcast = cli
            .wol
            .get(1)
            .cloned()
            .unwrap_or_else(|| "255.255.255.255".to_string());
        match tools::send_wol(mac, &bcast) {
            Ok(info) => println!("{info}"),
            Err(e) => {
                eprintln!("termect --wol: {e}");
                std::process::exit(2);
            }
        }
        return;
    }

    if let Err(e) = app::run(cli.cwd, cli.ssh) {
        eprintln!("termect: {e:#}");
        std::process::exit(1);
    }
}
