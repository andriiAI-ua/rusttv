//! `rusttv screensaver ...`: choose RustTV's photo screensaver as the TV's
//! screensaver, put the one before back, or show which one the TV starts
//! (SCREENSAVER.md). Setting (R2).

use std::path::{Path, PathBuf};

use clap::Subcommand;
use rusttv_core::{
    Adb, FileJournal, JournalStatus, JournalStore, SCREENSAVER_SET, ScreensaverStatus,
};

use crate::launcher::{
    ChangeReport, apply_recorded, confirm, require_terminal, restore_journal, show_plan,
};
use crate::{CliError, Target, output};

#[derive(Debug, Subcommand)]
pub(crate) enum ScreensaverAction {
    /// Show which screensaver the TV starts when it is idle, and whether
    /// the installed RustTV launcher has its photo screensaver. Read-only.
    Status {
        #[command(flatten)]
        target: Target,
    },
    /// Make RustTV's photo screensaver the TV's screensaver (`settings put
    /// secure screensaver_components`), recording the one before. Shows the
    /// plan and asks you to type a confirmation. Undo with `screensaver
    /// restore`.
    Set {
        #[command(flatten)]
        target: Target,
        /// Only show the plan; change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Put back the screensaver that `screensaver set` replaced, leaving one
    /// changed since (e.g. in the TV's settings) as it is. Shows the plan
    /// and asks you to type a confirmation.
    Restore {
        #[command(flatten)]
        target: Target,
        /// Journal file to restore from; by default the newest restorable
        /// `screensaver-set` journal for this device's firmware.
        #[arg(long)]
        journal: Option<PathBuf>,
        /// Only show the plan; change nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

pub(crate) fn run(adb: &dyn Adb, action: &ScreensaverAction, json: bool) -> Result<(), CliError> {
    match action {
        ScreensaverAction::Status { target } => status(adb, target, json),
        ScreensaverAction::Set { target, dry_run } => set(adb, target, *dry_run, json),
        ScreensaverAction::Restore {
            target,
            journal,
            dry_run,
        } => restore(adb, target, journal.as_deref(), *dry_run, json),
    }
}

/// `rusttv screensaver status`.
fn status(adb: &dyn Adb, target: &Target, json: bool) -> Result<(), CliError> {
    let serial = target.resolve(adb)?;
    let status = rusttv_core::screensaver_status(adb, &serial)?;
    if json {
        output::print_json(&status);
    } else {
        print_status(&status);
    }
    Ok(())
}

fn print_status(status: &ScreensaverStatus) {
    match &status.components {
        Some(components) if status.rusttv => {
            println!("Screensaver: {components} (RustTV's photo screensaver)");
        }
        Some(components) => println!("Screensaver: {components}"),
        None => println!("Screensaver: the TV's default (screensaver_components is unset)"),
    }
    match status.enabled.as_deref() {
        Some("0") => println!(
            "Off on this TV (screensaver_enabled is 0): the TV turns the screen off instead."
        ),
        Some(value) => println!("screensaver_enabled: {value}"),
        None => println!("screensaver_enabled: unset (the TV's default)"),
    }
    match status.launcher_has_screensaver {
        None => println!("RustTV launcher: not installed"),
        Some(true) => println!("RustTV launcher: has the photo screensaver"),
        Some(false) => {
            println!("RustTV launcher: no photo screensaver yet (`rusttv launcher upgrade`)");
        }
    }
}

/// `rusttv screensaver set`.
fn set(adb: &dyn Adb, target: &Target, dry_run: bool, json: bool) -> Result<(), CliError> {
    if !dry_run {
        require_terminal()?;
    }
    let serial = target.resolve(adb)?;
    let plan = rusttv_core::screensaver_plan(adb, &serial)?;
    show_plan(&plan, dry_run, json);
    if dry_run {
        return Ok(());
    }
    let approval = confirm(&plan)?;
    let (path, journal) = apply_recorded(adb, &plan, &approval, SCREENSAVER_SET, None)?;
    if json {
        output::print_json(&ChangeReport {
            journal: path.display().to_string(),
            status: journal.status,
        });
    } else {
        println!("\nDone: the TV starts RustTV's photo screensaver when it is idle.");
        println!("Journal: {}", path.display());
        println!("Undo with `rusttv screensaver restore`.");
    }
    Ok(())
}

/// `rusttv screensaver restore`.
fn restore(
    adb: &dyn Adb,
    target: &Target,
    journal: Option<&Path>,
    dry_run: bool,
    json: bool,
) -> Result<(), CliError> {
    if !dry_run {
        require_terminal()?;
    }
    let serial = target.resolve(adb)?;
    let (path, mut journal) = match journal {
        Some(path) => (path.to_owned(), rusttv_core::load_journal(path)?),
        None => {
            let fingerprint = rusttv_core::device_fingerprint(adb, &serial)?;
            let search = rusttv_core::find_restorable_journal(
                &rusttv_core::journals_dir()?,
                SCREENSAVER_SET,
                &fingerprint,
            );
            for file in &search.unreadable {
                output::print_note(&format!(
                    "warning: skipped {}, which can't be read. If it is a screensaver change \
                     that still needs restoring, fix it and pass `--journal {0}`. Reason: {}",
                    file.path.display(),
                    file.error
                ));
            }
            search.found?
        }
    };
    let plan = match rusttv_core::screensaver_restore_plan(adb, &serial, &mut journal) {
        Ok(plan) => plan,
        Err(error) => {
            // Nothing is left to undo: record that, so the next restore
            // finds the journal before this one. Only a file on this
            // computer changes, never the device.
            if journal.status == JournalStatus::Restored && !dry_run {
                FileJournal::new(&path)
                    .save(&journal)
                    .map_err(rusttv_core::PlanError::journal)?;
                output::print_note(&format!(
                    "Marked {} restored: nothing in it is left to undo.",
                    path.display()
                ));
            }
            return Err(error.into());
        }
    };
    if !json {
        println!("Journal: {}\n", path.display());
    }
    show_plan(&plan, dry_run, json);
    if dry_run {
        return Ok(());
    }
    let approval = confirm(&plan)?;
    let left_as_is = restore_journal(adb, &plan, &approval, &path, &mut journal)?;
    for note in &left_as_is {
        output::print_note(note);
    }
    if json {
        output::print_json(&ChangeReport {
            journal: path.display().to_string(),
            status: journal.status,
        });
    } else {
        println!("\nDone: the screensaver from before is back.");
    }
    Ok(())
}
