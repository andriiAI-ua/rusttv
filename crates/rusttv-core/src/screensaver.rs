//! The TV's screensaver (SCREENSAVER.md): which dream service Android starts
//! when the TV is idle. RustTV's own, a photo screensaver, is a dream
//! service in the launcher's APK ([`RUSTTV_DREAM`]).
//!
//! Choosing it is a [`Plan`] with one R2 step,
//! [`DeviceCommand::SetScreensaver`], which records the value it found, so
//! its inverse and the journal's record of the original come from the
//! command alone. Restoring puts that value back, and leaves a value
//! changed since (e.g. in the TV's settings) as it is.

use serde::Serialize;

use crate::adb::Adb;
use crate::command::{
    DeviceCommand, DreamComponents, PackageName, RUSTTV_DREAM, ScreensaverKey, ScreensaverState,
};
use crate::error::AdbError;
use crate::journal::{Journal, JournalStatus, StepStatus};
use crate::plan::{Plan, PlanError, Step, device_fingerprint, restore_plan};

/// Plan name of `rusttv screensaver set`; its restore is `screensaver-set-restore`.
pub const SCREENSAVER_SET: &str = "screensaver-set";

/// The word a person types to approve `rusttv screensaver set`.
const CONFIRMATION: &str = "screensaver";

/// What `rusttv screensaver status` reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScreensaverStatus {
    /// `secure screensaver_components` as the TV prints it; `None` when unset.
    pub components: Option<String>,
    /// `secure screensaver_enabled` as the TV prints it; `None` when unset
    /// (Android then uses the TV's default, normally on).
    pub enabled: Option<String>,
    /// Whether the screensaver is RustTV's photo screensaver alone.
    pub rusttv: bool,
    /// Whether the installed RustTV launcher has the photo screensaver;
    /// `None` when the launcher isn't installed.
    pub launcher_has_screensaver: Option<bool>,
}

/// Reads the screensaver settings and the launcher's package. Read-only.
pub fn screensaver_status(adb: &dyn Adb, serial: &str) -> Result<ScreensaverStatus, AdbError> {
    let read = |key| {
        adb.run(serial, &DeviceCommand::ScreensaverSetting(key))
            .map(|output| Some(output.trim().to_owned()).filter(|value| value != "null"))
    };
    let components = read(ScreensaverKey::Components)?;
    let enabled = read(ScreensaverKey::Enabled)?;
    let info = adb.run(
        serial,
        &DeviceCommand::PackageInfo(PackageName::rusttv_launcher()),
    )?;
    let rusttv = components.as_deref().is_some_and(|text| {
        ScreensaverState::from_output(text).is_ok_and(|state| state.is_rusttv())
    });
    Ok(ScreensaverStatus {
        components,
        enabled,
        rusttv,
        launcher_has_screensaver: launcher_has_dream(&info),
    })
}

/// Whether the installed RustTV launcher has the photo screensaver, from
/// `dumpsys package ai.rusttv.launcher`: its service resolver table names
/// [`RUSTTV_DREAM`]. `None` when the launcher isn't installed.
pub fn launcher_has_dream(output: &str) -> Option<bool> {
    crate::history::launcher_grant(output)?;
    Some(
        output
            .lines()
            .any(|line| line.split_whitespace().any(|word| word == RUSTTV_DREAM)),
    )
}

/// Plans making RustTV's photo screensaver the TV's screensaver: one R2
/// step writing `secure screensaver_components`, which records the value
/// found first. Read-only.
///
/// Refused (`PRECONDITION_FAILED`) when the launcher isn't installed or has
/// no photo screensaver (an older version), when the screensaver already is
/// RustTV's, and when the current value isn't one RustTV could put back.
pub fn screensaver_plan(adb: &dyn Adb, serial: &str) -> Result<Plan, PlanError> {
    let fingerprint = device_fingerprint(adb, serial)?;
    let info = adb.run(
        serial,
        &DeviceCommand::PackageInfo(PackageName::rusttv_launcher()),
    )?;
    match launcher_has_dream(&info) {
        None => {
            return Err(PlanError::precondition(
                "the RustTV launcher isn't installed; install it with `rusttv launcher install`"
                    .to_owned(),
            ));
        }
        Some(false) => {
            return Err(PlanError::precondition(format!(
                "the installed RustTV launcher has no photo screensaver ({RUSTTV_DREAM}); \
                 upgrade it with `rusttv launcher upgrade`"
            )));
        }
        Some(true) => {}
    }
    let output = adb.run(
        serial,
        &DeviceCommand::ScreensaverSetting(ScreensaverKey::Components),
    )?;
    let from = ScreensaverState::from_output(&output).map_err(|error| {
        PlanError::precondition(format!(
            "RustTV couldn't put the current screensaver back later: {error}"
        ))
    })?;
    if from.is_rusttv() {
        return Err(PlanError::precondition(
            "nothing to do: the screensaver is RustTV's photo screensaver already".to_owned(),
        ));
    }
    let enabled = adb.run(
        serial,
        &DeviceCommand::ScreensaverSetting(ScreensaverKey::Enabled),
    )?;
    let before = match &from {
        ScreensaverState::Unset => "the TV's default screensaver (the setting is unset)".to_owned(),
        ScreensaverState::Components(components) => format!("{components}"),
    };
    let mut notes = vec![
        format!(
            "When the TV is idle, Android starts RustTV's photo screensaver ({RUSTTV_DREAM}) \
             instead of {before}."
        ),
        "Undo with `rusttv screensaver restore`: it puts the value above back.".to_owned(),
    ];
    if enabled.trim() == "0" {
        notes.push(
            "The screensaver is off on this TV (screensaver_enabled is 0), so the TV turns the \
             screen off instead. RustTV doesn't change that: turn the screensaver on in the \
             TV's settings."
                .to_owned(),
        );
    }
    let step = Step::new(
        DeviceCommand::SetScreensaver {
            to: ScreensaverState::Components(DreamComponents::rusttv()),
            from,
        },
        Vec::new(),
    );
    Plan::new(
        SCREENSAVER_SET,
        serial,
        &fingerprint,
        CONFIRMATION,
        vec![step],
        notes,
    )
}

/// Plans undoing a `screensaver set` from its journal: put back the value
/// it recorded. Read-only, but marks steps already undone in `journal`.
///
/// Only [`DeviceCommand::SetScreensaver`] steps; any other journal is
/// refused. A value already back is skipped; one changed since (neither
/// RustTV's nor the original) is left as is, and both are named in the
/// notes. If nothing is left, `PRECONDITION_FAILED` and `journal` is marked
/// restored, so a caller that saves it doesn't find it again.
pub fn screensaver_restore_plan(
    adb: &dyn Adb,
    serial: &str,
    journal: &mut Journal,
) -> Result<Plan, PlanError> {
    if journal.plan != SCREENSAVER_SET {
        return Err(PlanError::precondition(format!(
            "this is a `{}` journal, not a {SCREENSAVER_SET} journal",
            journal.plan
        )));
    }
    let fingerprint = device_fingerprint(adb, serial)?;
    let plan = restore_plan(journal, serial, &fingerprint)?;
    if !plan
        .steps()
        .iter()
        .all(|step| matches!(step.command(), DeviceCommand::SetScreensaver { .. }))
    {
        return Err(PlanError::precondition(
            "the journal asks for more than putting the screensaver back; refusing to restore \
             from it"
                .to_owned(),
        ));
    }
    let mut skipped = Vec::new();
    for step in &mut journal.steps {
        let DeviceCommand::SetScreensaver { to, from } = &step.command else {
            continue;
        };
        if !step.status.may_have_run() {
            continue;
        }
        let output = adb.run(
            serial,
            &DeviceCommand::ScreensaverSetting(ScreensaverKey::Components),
        )?;
        // An invalid value now is neither ours nor the original: the undo
        // puts the original back, and its verification reports a failure.
        let Ok(now) = ScreensaverState::from_output(&output) else {
            continue;
        };
        if now == *from {
            step.status = StepStatus::Undone;
            skipped.push(format!("Skipped: the screensaver is {from} again already."));
        } else if now != *to {
            step.status = StepStatus::Undone;
            skipped.push(format!(
                "Skipped: the screensaver is {now} now, not the {to} RustTV set (changed since, \
                 e.g. in the TV's settings); left as is."
            ));
        }
    }
    if !journal.steps.iter().any(|step| step.status.may_have_run()) {
        journal.status = JournalStatus::Restored;
        return Err(PlanError::precondition(format!(
            "nothing to restore: {}",
            skipped.join(" ")
        )));
    }
    Ok(restore_plan(journal, serial, &fingerprint)?.with_notes(skipped))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::command::RiskClass;
    use crate::journal::tests::MemoryJournal;
    use crate::plan::{Check, apply, restore};

    const SERIAL: &str = "tv";
    const GETPROP: &str = include_str!("fixtures/philips-65oled818-api34/getprop.txt");
    const BACKDROP: &str = "com.google.android.apps.tv.dreamx/.service.Backdrop";

    /// `dumpsys package ai.rusttv.launcher`, with or without the dream.
    fn dumpsys(dream: bool) -> String {
        let services = if dream {
            "Service Resolver Table:\n  Non-Data Actions:\n      \
             android.service.dreams.DreamService:\n        1a2b3c4 \
             ai.rusttv.launcher/.PhotoDream filter 5d6e7f8\n\n"
        } else {
            ""
        };
        format!(
            "{services}Packages:\n  Package [ai.rusttv.launcher] (1):\n    flags=[ HAS_CODE ]\n"
        )
    }

    fn dreams(text: &str) -> ScreensaverState {
        ScreensaverState::Components(DreamComponents::new(text).unwrap())
    }

    fn ours() -> ScreensaverState {
        ScreensaverState::Components(DreamComponents::rusttv())
    }

    /// A TV that keeps `screensaver_components` in memory.
    struct DreamTv {
        launcher: Option<bool>,
        components: RefCell<ScreensaverState>,
        enabled: &'static str,
        refuse_write: bool,
        writes: RefCell<Vec<DeviceCommand>>,
    }

    impl DreamTv {
        fn new(components: ScreensaverState) -> Self {
            Self {
                launcher: Some(true),
                components: RefCell::new(components),
                enabled: "1\n",
                refuse_write: false,
                writes: RefCell::new(Vec::new()),
            }
        }

        fn now(&self) -> ScreensaverState {
            self.components.borrow().clone()
        }
    }

    impl Adb for DreamTv {
        fn run(&self, serial: &str, command: &DeviceCommand) -> Result<String, AdbError> {
            let refuse = || {
                AdbError::from_failure(serial, &command.adb_args(), "exit 1".to_owned(), "refused")
            };
            match command {
                DeviceCommand::GetProperties => Ok(GETPROP.to_owned()),
                DeviceCommand::PackageInfo(_) => Ok(match self.launcher {
                    None => "Unable to find package: ai.rusttv.launcher\n".to_owned(),
                    Some(dream) => dumpsys(dream),
                }),
                DeviceCommand::ScreensaverSetting(ScreensaverKey::Components) => {
                    Ok(match &*self.components.borrow() {
                        ScreensaverState::Unset => "null\n".to_owned(),
                        ScreensaverState::Components(list) => format!("{list}\n"),
                    })
                }
                DeviceCommand::ScreensaverSetting(ScreensaverKey::Enabled) => {
                    Ok(self.enabled.to_owned())
                }
                DeviceCommand::SetScreensaver { to, .. } => {
                    self.writes.borrow_mut().push(command.clone());
                    if self.refuse_write {
                        return Err(refuse());
                    }
                    *self.components.borrow_mut() = to.clone();
                    Ok(String::new())
                }
                _ => Err(refuse()),
            }
        }

        fn run_binary(
            &self,
            serial: &str,
            command: &DeviceCommand,
            _stdin: &[u8],
        ) -> Result<Vec<u8>, AdbError> {
            self.run(serial, command).map(String::into_bytes)
        }

        fn devices(&self) -> Result<Vec<crate::device::DeviceEntry>, AdbError> {
            Ok(Vec::new())
        }

        fn connect(
            &self,
            address: &crate::device::DeviceAddress,
        ) -> Result<crate::device::ConnectOutcome, AdbError> {
            Err(AdbError::connect_failed(
                address.to_string(),
                "no network".to_owned(),
            ))
        }
    }

    fn apply_on(tv: &DreamTv, store: &mut MemoryJournal) -> Result<Journal, PlanError> {
        let plan = screensaver_plan(tv, SERIAL)?;
        let approval = plan.approve("screensaver").unwrap();
        apply(tv, &plan, &approval, store, &|_| {})
    }

    #[test]
    fn set_records_the_old_screensaver_and_restore_puts_it_back() {
        let tv = DreamTv::new(dreams(BACKDROP));
        let plan = screensaver_plan(&tv, SERIAL).unwrap();
        assert_eq!(plan.name(), SCREENSAVER_SET);
        assert_eq!(plan.confirmation(), "screensaver");
        assert_eq!(plan.max_risk(), RiskClass::Setting);
        let dry = plan.dry_run();
        assert!(
            dry.steps[0]
                .undo
                .as_deref()
                .unwrap()
                .contains(&format!("put secure screensaver_components {BACKDROP}")),
            "{dry}"
        );
        assert!(dry.to_string().contains(BACKDROP), "{dry}");

        let mut store = MemoryJournal::default();
        let mut journal = apply_on(&tv, &mut store).unwrap();
        assert_eq!(journal.status, JournalStatus::Applied);
        assert_eq!(tv.now(), ours());
        assert_eq!(
            store.saves[0].steps[0].original_state,
            Some(Check::ScreensaverIs(dreams(BACKDROP)))
        );

        let plan = screensaver_restore_plan(&tv, SERIAL, &mut journal).unwrap();
        assert_eq!(plan.confirmation(), "restore");
        let approval = plan.approve("restore").unwrap();
        let notes = restore(&tv, &plan, &approval, &mut journal, &mut store).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(journal.status, JournalStatus::Restored);
        assert_eq!(tv.now(), dreams(BACKDROP));
    }

    #[test]
    fn an_unset_screensaver_is_deleted_again_on_restore() {
        let tv = DreamTv::new(ScreensaverState::Unset);
        let mut store = MemoryJournal::default();
        let mut journal = apply_on(&tv, &mut store).unwrap();
        let plan = screensaver_restore_plan(&tv, SERIAL, &mut journal).unwrap();
        assert!(
            plan.dry_run().steps[0]
                .command
                .contains("settings delete secure screensaver_components"),
            "{}",
            plan.dry_run()
        );
        let approval = plan.approve("restore").unwrap();
        restore(&tv, &plan, &approval, &mut journal, &mut store).unwrap();
        assert_eq!(tv.now(), ScreensaverState::Unset);
    }

    #[test]
    fn a_refused_write_rolls_back_and_changes_nothing() {
        let tv = DreamTv {
            refuse_write: true,
            ..DreamTv::new(dreams(BACKDROP))
        };
        let mut store = MemoryJournal::default();
        let error = apply_on(&tv, &mut store).unwrap_err();
        assert_eq!(error.code(), "ROLLED_BACK", "{error}");
        assert_eq!(tv.now(), dreams(BACKDROP));
    }

    #[test]
    fn restore_leaves_a_screensaver_changed_since_as_it_is() {
        let tv = DreamTv::new(dreams(BACKDROP));
        let mut store = MemoryJournal::default();
        let mut journal = apply_on(&tv, &mut store).unwrap();
        // The person picked another screensaver in the TV's settings.
        *tv.components.borrow_mut() = dreams("com.example.dream/.Dream");
        let error = screensaver_restore_plan(&tv, SERIAL, &mut journal).unwrap_err();
        assert_eq!(error.code(), "PRECONDITION_FAILED");
        assert!(error.to_string().contains("changed since"), "{error}");
        assert_eq!(journal.status, JournalStatus::Restored);
        assert_eq!(tv.now(), dreams("com.example.dream/.Dream"));
        // Put back by hand already: nothing to do either.
        let mut journal = apply_on(&DreamTv::new(dreams(BACKDROP)), &mut store).unwrap();
        let back = DreamTv::new(dreams(BACKDROP));
        let error = screensaver_restore_plan(&back, SERIAL, &mut journal).unwrap_err();
        assert!(error.to_string().contains("again already"), "{error}");
    }

    #[test]
    fn set_is_refused_without_the_dream_when_ours_already_or_unrestorable() {
        let missing = DreamTv {
            launcher: None,
            ..DreamTv::new(dreams(BACKDROP))
        };
        let error = screensaver_plan(&missing, SERIAL).unwrap_err();
        assert!(error.to_string().contains("isn't installed"), "{error}");
        let old = DreamTv {
            launcher: Some(false),
            ..DreamTv::new(dreams(BACKDROP))
        };
        let error = screensaver_plan(&old, SERIAL).unwrap_err();
        assert!(error.to_string().contains("launcher upgrade"), "{error}");
        let already = DreamTv::new(ours());
        let error = screensaver_plan(&already, SERIAL).unwrap_err();
        assert_eq!(error.code(), "PRECONDITION_FAILED");
        assert!(already.writes.borrow().is_empty());
        let odd = OddTv(DreamTv::new(ScreensaverState::Unset));
        let error = screensaver_plan(&odd, SERIAL).unwrap_err();
        assert!(error.to_string().contains("couldn't put"), "{error}");
    }

    /// A TV whose screensaver value has shell syntax in it.
    struct OddTv(DreamTv);

    impl Adb for OddTv {
        fn run(&self, serial: &str, command: &DeviceCommand) -> Result<String, AdbError> {
            match command {
                DeviceCommand::ScreensaverSetting(ScreensaverKey::Components) => {
                    Ok("com.example/.Outer$Inner\n".to_owned())
                }
                _ => self.0.run(serial, command),
            }
        }

        fn run_binary(
            &self,
            serial: &str,
            command: &DeviceCommand,
            stdin: &[u8],
        ) -> Result<Vec<u8>, AdbError> {
            self.0.run_binary(serial, command, stdin)
        }

        fn devices(&self) -> Result<Vec<crate::device::DeviceEntry>, AdbError> {
            self.0.devices()
        }

        fn connect(
            &self,
            address: &crate::device::DeviceAddress,
        ) -> Result<crate::device::ConnectOutcome, AdbError> {
            self.0.connect(address)
        }
    }

    #[test]
    fn a_screensaver_off_on_the_tv_is_named_in_the_plan() {
        let tv = DreamTv {
            enabled: "0\n",
            ..DreamTv::new(dreams(BACKDROP))
        };
        let plan = screensaver_plan(&tv, SERIAL).unwrap();
        assert!(
            plan.dry_run()
                .to_string()
                .contains("screensaver_enabled is 0"),
            "{}",
            plan.dry_run()
        );
    }

    #[test]
    fn status_reads_both_settings_and_the_launcher() {
        let tv = DreamTv::new(ours());
        let status = screensaver_status(&tv, SERIAL).unwrap();
        assert_eq!(
            status,
            ScreensaverStatus {
                components: Some(RUSTTV_DREAM.to_owned()),
                enabled: Some("1".to_owned()),
                rusttv: true,
                launcher_has_screensaver: Some(true),
            }
        );
        let tv = DreamTv {
            launcher: None,
            ..DreamTv::new(ScreensaverState::Unset)
        };
        let status = screensaver_status(&tv, SERIAL).unwrap();
        assert_eq!(status.components, None);
        assert!(!status.rusttv);
        assert_eq!(status.launcher_has_screensaver, None);
    }

    #[test]
    fn a_journal_of_another_plan_is_refused() {
        let tv = DreamTv::new(dreams(BACKDROP));
        let mut store = MemoryJournal::default();
        let mut journal = apply_on(&tv, &mut store).unwrap();
        journal.plan = "optimize-reduced-animations-v1".to_owned();
        let error = screensaver_restore_plan(&tv, SERIAL, &mut journal).unwrap_err();
        assert!(
            error.to_string().contains("not a screensaver-set"),
            "{error}"
        );
    }
}
