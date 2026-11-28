use anyhow::{Context, Result};
use clap::Subcommand;
use fiducial_declare::agents;
use fiducial_declare::session::{self, SessionOptions};

#[derive(Subcommand, Debug)]
pub enum WorkbenchCmd {
    /// Write agent rules, deny rules, ignore rules and the pre-commit guard
    Setup,
    /// Count the sessions on this machine and show their state
    Status,
    /// Wipe every session that is dead or past its deadline
    Sweep,
}

pub fn run(cmd: WorkbenchCmd) -> Result<()> {
    let repo = std::env::current_dir().context("reading the working directory")?;
    let root = SessionOptions::default_root();
    match cmd {
        WorkbenchCmd::Setup => {
            let report = agents::setup(&repo, &root).context("writing the guard rails")?;
            if report.written.is_empty() {
                println!("workbench: guard rails already in place");
            }
            for file in &report.written {
                println!("workbench: wrote {file}");
            }
            for note in &report.notes {
                println!("workbench: note: {note}");
            }
            Ok(())
        }
        WorkbenchCmd::Status => {
            let sessions = session::list(&root);
            println!("sessions: {}", sessions.len());
            for s in sessions {
                let state = match (s.live, s.expired) {
                    (true, false) => "live",
                    (true, true) => "expired",
                    (false, _) => "dead",
                };
                println!("  {} {state}", s.id);
            }
            Ok(())
        }
        WorkbenchCmd::Sweep => {
            let wiped = session::sweep(&root).context("sweeping sessions")?;
            println!("wiped: {wiped}");
            Ok(())
        }
    }
}
