// Some helper APIs and fields are kept for planned features (see ROADMAP.md).
#![allow(dead_code)]

mod app;
mod config;
mod input;
mod matrix;
mod menu;
mod s3;
mod secrets;
mod session;
mod sftp;
mod ssh;
mod stats;
mod term;
mod theme;
mod tools;
mod tunnel;
mod ui;
mod update;
mod util;

use clap::Parser;

/// Termect — an all-in-one terminal workspace, in the terminal.
#[derive(Parser, Debug)]
#[command(name = "termect", version, about, long_about = None)]
struct Cli {
    /// Internal: act as SSH_ASKPASS and print TERMECT_ASKPASS_SECRET.
    #[arg(long, hide = true)]
    askpass: bool,

    /// Internal: prompt argument passed by OpenSSH to SSH_ASKPASS.
    #[arg(hide = true, value_name = "PROMPT", allow_hyphen_values = true)]
    askpass_prompt: Option<String>,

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

/// OpenSSH invokes SSH_ASKPASS with the prompt as a positional argument, not
/// with our internal `--askpass` flag. Treat that invocation as askpass when
/// the secret is available so the helper does not try to start the TUI (which
/// has no terminal and fails with a broken pipe).
fn is_askpass_invocation(cli: &Cli, secret_available: bool) -> bool {
    cli.askpass || (secret_available && cli.askpass_prompt.is_some())
}

fn main() {
    let cli = Cli::parse();

    let secret_available = std::env::var_os("TERMECT_ASKPASS_SECRET").is_some();
    if is_askpass_invocation(&cli, secret_available) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn askpass_accepts_openssh_prompt_argument() {
        let cli = Cli::try_parse_from(["termect", "--askpass", "user@host's password: "]).unwrap();
        assert!(cli.askpass);
        assert_eq!(cli.askpass_prompt.as_deref(), Some("user@host's password: "));
        assert!(is_askpass_invocation(&cli, false));
    }

    #[test]
    fn askpass_detects_openssh_prompt_without_internal_flag() {
        let cli = Cli::try_parse_from(["termect", "user@host's password: "]).unwrap();
        assert!(!cli.askpass);
        assert_eq!(cli.askpass_prompt.as_deref(), Some("user@host's password: "));
        assert!(is_askpass_invocation(&cli, true));
        assert!(!is_askpass_invocation(&cli, false));
    }
}
