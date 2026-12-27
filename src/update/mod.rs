//! Bardwidth v0.18.0 | Recoverable portable updates with package management guards.
mod distribution;
// Keep Windows recovery tests available in the Linux test build.
#[cfg(any(windows, test))]
#[cfg_attr(all(test, not(windows)), allow(dead_code))]
mod install;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, test))]
mod package;
mod release;
#[cfg(any(windows, test))]
mod transaction;

pub(crate) use distribution::packaged_installation;
#[cfg(windows)]
use install as platform;
#[cfg(windows)]
pub(crate) use install::{confirm_startup, finish_restart, recover_startup_failure};
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "linux")]
pub(crate) use linux::{confirm_startup, desktop_id, finish_restart, recover_startup_failure};

use eframe::egui::{Context, ViewportCommand};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const OPT_IN: &[u8] = b"check-on-startup\n";

pub(crate) enum Status {
    Idle,
    PackageManaged,
    Checking,
    Current,
    Available(release::Release),
    Installing,
    Restarting,
    Error(String),
}

enum Outcome {
    Checked(Option<release::Release>),
    Downloaded(platform::Prepared),
}

type ResultMessage = Result<Outcome, String>;

pub(crate) struct Updates {
    pub(crate) status: Status,
    pub(crate) automatic: bool,
    pub(crate) preference_error: bool,
    preference: Option<PathBuf>,
    pending: Option<Receiver<ResultMessage>>,
    portable_allowed: bool,
}

impl Updates {
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn fixture() -> Self {
        Self::for_distribution(None, Ok(false))
    }

    pub(crate) fn new(ctx: &Context) -> Self {
        #[cfg(windows)]
        let preference = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Bardwidth").join("update-checks.enabled"));
        #[cfg(target_os = "linux")]
        let preference = linux::preference_path();
        let mut updates = Self::for_distribution(preference, packaged_installation());
        if let Some(notice) = platform::take_startup_notice() {
            updates.status = Status::Error(notice);
        }
        if updates.automatic && !matches!(updates.status, Status::Error(_)) {
            updates.check(ctx);
        }
        updates
    }

    fn load(preference: Option<PathBuf>) -> Self {
        let automatic = preference.as_ref().is_some_and(|file| {
            fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && m.len() == OPT_IN.len() as u64)
                && fs::read(file).is_ok_and(|bytes| bytes == OPT_IN)
        });
        Self {
            status: Status::Idle,
            automatic,
            preference_error: false,
            preference,
            pending: None,
            portable_allowed: true,
        }
    }

    fn for_distribution(preference: Option<PathBuf>, packaged: Result<bool, String>) -> Self {
        match packaged {
            Ok(false) => Self::load(preference),
            other => Self {
                status: match other {
                    Ok(true) => Status::PackageManaged,
                    Err(error) => Status::Error(error),
                    Ok(false) => unreachable!(),
                },
                automatic: false,
                preference_error: false,
                preference: None,
                pending: None,
                portable_allowed: false,
            },
        }
    }

    pub(crate) fn set_automatic(&mut self, enabled: bool) {
        if !self.portable_allowed {
            return;
        }
        let saved = self.preference.as_ref().is_some_and(|file| {
            if enabled {
                file.parent().is_some_and(|dir| {
                    let persist = || -> std::io::Result<()> {
                        fs::create_dir_all(dir)?;
                        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
                        temp.write_all(OPT_IN)?;
                        temp.as_file().sync_all()?;
                        temp.persist(file)?;
                        Ok(())
                    };
                    persist().is_ok()
                })
            } else {
                match fs::remove_file(file) {
                    Ok(()) => true,
                    Err(e) => e.kind() == std::io::ErrorKind::NotFound,
                }
            }
        });
        self.preference_error = !saved;
        if saved {
            self.automatic = enabled;
        }
    }

    pub(crate) fn portable_allowed(&self) -> bool {
        self.portable_allowed
    }

    pub(crate) fn busy(&self) -> bool {
        matches!(
            self.status,
            Status::Checking | Status::Installing | Status::Restarting
        )
    }

    fn run(
        &mut self,
        ctx: &Context,
        status: Status,
        operation: impl FnOnce() -> ResultMessage + Send + 'static,
    ) {
        if self.busy() || !self.portable_allowed {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        match thread::Builder::new()
            .name("bardwidth-update".into())
            .spawn(move || {
                let _ = tx.send(operation());
                repaint.request_repaint();
            }) {
            Ok(_) => {
                self.status = status;
                self.pending = Some(rx);
            }
            Err(_) => {
                self.status = Status::Error("Could not start the update task. Try again.".into())
            }
        }
    }

    pub(crate) fn check(&mut self, ctx: &Context) {
        self.run(ctx, Status::Checking, || {
            release::check().map(Outcome::Checked)
        });
    }

    pub(crate) fn install(&mut self, ctx: &Context) {
        let Status::Available(release) = &self.status else {
            return;
        };
        let release = release.clone();
        self.run(ctx, Status::Installing, move || {
            platform::prepare(&release).map(Outcome::Downloaded)
        });
    }

    pub(crate) fn poll(&mut self, ctx: &Context) {
        let Some(pending) = &self.pending else { return };
        let message = match pending.try_recv() {
            Ok(msg) => msg,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The update task stopped. Try again.".into()),
        };
        self.pending = None;
        self.status = match message {
            Ok(Outcome::Checked(Some(release))) => Status::Available(release),
            Ok(Outcome::Checked(None)) => Status::Current,
            Ok(Outcome::Downloaded(prepared)) => match prepared.restart() {
                Ok(()) => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    Status::Restarting
                }
                Err(error) => Status::Error(error),
            },
            Err(error) => Status::Error(error),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_disabled_startup_are_offline_and_consent_survives_restart() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("choice");
        let load = || Updates::load(Some(path.clone()));
        let mut initial = load();
        assert!(!initial.automatic && initial.pending.is_none());
        initial.install(&Context::default());
        assert!(matches!(initial.status, Status::Idle));
        initial.set_automatic(true);
        assert!(initial.pending.is_none());
        let mut restarted = load();
        assert!(restarted.automatic);
        restarted.set_automatic(false);
        assert!(!load().automatic);
        fs::write(&path, b"invalid").unwrap();
        assert!(!load().automatic && !Updates::load(None).automatic);
    }

    #[test]
    fn repeated_clicks_during_a_check_do_not_start_another_task() {
        let ctx = Context::default();
        let mut updater = Updates::load(None);
        let (tx, rx) = mpsc::channel();
        updater.pending = Some(rx);
        updater.status = Status::Checking;
        updater.run(&ctx, Status::Installing, || panic!("duplicate request"));
        tx.send(Ok(Outcome::Checked(None))).unwrap();
        updater.poll(&ctx);
        assert!(matches!(updater.status, Status::Current));
        assert!(!updater.busy() && updater.pending.is_none());
    }

    #[test]
    fn packaged_installs_never_read_consent_start_network_or_change_files() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("choice");
        fs::write(&path, OPT_IN).unwrap();
        let mut updater = Updates::for_distribution(Some(path.clone()), Ok(true));
        assert!(matches!(updater.status, Status::PackageManaged));
        assert!(!updater.automatic && updater.preference.is_none());
        updater.set_automatic(false);
        updater.check(&Context::default());
        updater.install(&Context::default());
        updater.run(&Context::default(), Status::Checking, || {
            panic!("package network task")
        });
        assert!(updater.pending.is_none());
        assert_eq!(fs::read(path).unwrap(), OPT_IN);

        let mut unknown = Updates::for_distribution(None, Err("identity unavailable".into()));
        unknown.run(&Context::default(), Status::Checking, || {
            panic!("unknown installation task")
        });
        assert!(matches!(unknown.status, Status::Error(_)));
        assert!(unknown.pending.is_none());
    }
}
