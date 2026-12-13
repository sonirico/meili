mod auth;
mod cache;
mod cli;
mod demo;
mod gmail;
mod mail;
mod profile;
mod provider;
mod tui;

use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use crate::cache::Cache;
use crate::cli::MailCmd;
use crate::demo::Demo;
use crate::gmail::{AuthMode, Client};
use crate::profile::ProfileCmd;
use crate::provider::Provider;

#[derive(Parser)]
#[command(
    name = "meili",
    about = "Gmail from the terminal: a TUI, and commands for bulk work",
    after_help = "Run without a subcommand to open the TUI."
)]
struct Cli {
    /// Use an invented in-memory mailbox instead of Gmail; no account needed
    #[arg(long, global = true)]
    demo: bool,
    /// Use this profile for one run instead of the active one
    #[arg(long, global = true, value_parser = profile::name)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Open the browser once and store the token
    Login,
    /// One profile per account: switch between them and list them
    Profile {
        #[command(subcommand)]
        cmd: ProfileCmd,
    },
    /// Non-interactive commands over the mailbox
    Mail {
        #[command(subcommand)]
        cmd: MailCmd,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let msg = format!("{e:#}");
            if msg.contains("rateLimitExceeded") {
                eprintln!(
                    "Gmail quota exceeded (6000 units per minute per user); wait a minute and retry"
                );
            } else {
                eprintln!("{msg}");
            }
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let rt = tokio::runtime::Runtime::new()?;
    if cli.demo {
        let client = Demo::new();
        return match cli.command {
            Some(Command::Login) => bail!("--demo has no account to log in to"),
            Some(Command::Profile { .. }) => bail!("--demo has no profiles"),
            Some(Command::Mail { cmd }) => rt.block_on(cli::run(&client, cmd)),
            None => tui::run(&client, &rt),
        };
    }
    let root = dirs::config_dir().context("no config dir")?.join("meili");
    let active = match cli.profile {
        Some(name) => name,
        None => profile::active(&root)?,
    };
    let cfg = root.join("profiles").join(&active);
    match cli.command {
        Some(Command::Profile { cmd }) => profile::run(&root, &active, cmd),
        Some(Command::Login) => {
            let client = rt.block_on(Client::new(&cfg, AuthMode::Login, open_cache(&active)?))?;
            let email = rt.block_on(client.email())?;
            eprintln!(
                "logged in as {email}; token saved to {}",
                cfg.join("token.json").display()
            );
            Ok(())
        }
        Some(Command::Mail { cmd }) => {
            let client =
                rt.block_on(Client::new(&cfg, AuthMode::Existing, open_cache(&active)?))?;
            rt.block_on(cli::run(&client, cmd))
        }
        None => {
            let client =
                rt.block_on(Client::new(&cfg, AuthMode::Existing, open_cache(&active)?))?;
            tui::run(&client, &rt)
        }
    }
}

fn open_cache(profile: &str) -> Result<Cache> {
    Cache::open(
        &dirs::cache_dir()
            .context("no cache dir")?
            .join("meili")
            .join(profile)
            .join("gmail.sqlite"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("meili").chain(args.iter().copied()))
    }

    #[test]
    fn mutation_without_selection_fails() {
        assert!(parse(&["mail", "delete"]).is_err());
    }

    #[test]
    fn two_selections_fail() {
        assert!(parse(&["mail", "delete", "--label=a", "--query=b"]).is_err());
        assert!(parse(&["mail", "delete", "--query=b", "ID"]).is_err());
    }

    #[test]
    fn list_limit_combines_with_selection() {
        assert!(parse(&["mail", "list", "--query=a", "--limit=3"]).is_ok());
        assert!(parse(&["mail", "list", "--label=a", "--all"]).is_ok());
        assert!(parse(&["mail", "list", "--label=a", "--query=b"]).is_err());
        assert!(parse(&["mail", "list", "--limit=3", "--all"]).is_err());
    }

    #[test]
    fn attachments_needs_selection_and_out() {
        assert!(parse(&["mail", "attachments", "--out=x", "--query=a"]).is_ok());
        assert!(parse(&["mail", "attachments", "--out=x", "ID1", "ID2"]).is_ok());
        assert!(parse(&["mail", "attachments", "--out=x"]).is_err());
        assert!(parse(&["mail", "attachments", "--query=a"]).is_err());
    }

    #[test]
    fn send_needs_to_subject_and_body() {
        assert!(parse(&["mail", "send", "--to=a@b", "--subject=s", "--body=-"]).is_ok());
        assert!(
            parse(&[
                "mail",
                "send",
                "--to=a@b",
                "--to=c@d",
                "--subject=s",
                "--body=x",
                "--attach=f.pdf"
            ])
            .is_ok()
        );
        assert!(parse(&["mail", "send", "--subject=s", "--body=-"]).is_err());
        assert!(parse(&["mail", "send", "--to=a@b", "--body=-"]).is_err());
        assert!(parse(&["mail", "send", "--to=a@b", "--subject=s"]).is_err());
    }

    #[test]
    fn send_reply_to_replaces_to_and_subject() {
        assert!(parse(&["mail", "send", "--reply-to=ID", "--body=-"]).is_ok());
        assert!(parse(&["mail", "send", "--reply-to=ID", "--to=a@b", "--body=-"]).is_ok());
        assert!(parse(&["mail", "send", "--reply-to=ID"]).is_err());
    }

    #[test]
    fn label_name_and_label_selection_coexist() {
        assert!(parse(&["mail", "label", "work", "--label=newsletters"]).is_ok());
        assert!(parse(&["mail", "label", "work", "--remove", "--query=from:x"]).is_ok());
        assert!(parse(&["mail", "label", "work", "ID1"]).is_ok());
        assert!(parse(&["mail", "label", "work"]).is_err());
    }

    #[test]
    fn demo_goes_before_or_after_the_subcommand() {
        assert!(parse(&["--demo"]).is_ok_and(|c| c.demo));
        assert!(parse(&["--demo", "mail", "list"]).is_ok_and(|c| c.demo));
        assert!(parse(&["mail", "list", "--demo"]).is_ok_and(|c| c.demo));
        assert!(parse(&["mail", "list"]).is_ok_and(|c| !c.demo));
    }

    #[test]
    fn profile_use_needs_a_plain_name() {
        assert!(parse(&["profile", "use", "work"]).is_ok());
        assert!(parse(&["profile", "ls"]).is_ok());
        assert!(parse(&["profile", "use"]).is_err());
        assert!(parse(&["profile", "use", "../work"]).is_err());
    }

    #[test]
    fn profile_flag_goes_before_or_after_the_subcommand() {
        assert!(parse(&["--profile=work"]).is_ok_and(|c| c.profile.as_deref() == Some("work")));
        assert!(
            parse(&["mail", "list", "--profile=work"])
                .is_ok_and(|c| c.profile.as_deref() == Some("work"))
        );
        assert!(parse(&["mail", "list"]).is_ok_and(|c| c.profile.is_none()));
        assert!(parse(&["--profile=a/b"]).is_err());
    }

    #[test]
    fn blank_query_fails() {
        assert!(parse(&["mail", "delete", "--query="]).is_err());
        assert!(parse(&["mail", "delete", "--query=  "]).is_err());
    }
}
