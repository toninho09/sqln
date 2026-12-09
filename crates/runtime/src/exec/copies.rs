//! The copies of the files at URLs. A connection that reads a file at an URL can read a
//! copy on this computer instead: the copy lives in the temporary folder of the system,
//! in the folder of its connection, and it leaves when the connection closes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::ConnectionId;

const COPY_PREFIX: &str = "sqln-copy-";

/// The folder of the copies of each connection, and the stop signal of its copy.
#[derive(Default)]
pub(super) struct Copies {
    entries: Mutex<HashMap<ConnectionId, Entry>>,
}

struct Entry {
    folder: PathBuf,
    cancel: CancellationToken,
}

impl Copies {
    /// Makes the path of a new copy of a connection, and the signal that stops it. A
    /// copy that was in progress stops.
    pub(super) fn start(
        &self,
        connection: ConnectionId,
        name: &str,
    ) -> std::io::Result<(PathBuf, CancellationToken)> {
        let folder = std::env::temp_dir().join(format!(
            "{COPY_PREFIX}{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&folder)?;
        let dest = folder.join(name);
        let cancel = CancellationToken::new();
        let old = self.lock().insert(
            connection,
            Entry {
                folder,
                cancel: cancel.clone(),
            },
        );
        if let Some(old) = old {
            old.cancel.cancel();
            remove_folder(&old.folder);
        }
        Ok((dest, cancel))
    }

    /// Stops the copy of a connection that is in progress.
    pub(super) fn stop(&self, connection: ConnectionId) {
        if let Some(entry) = self.lock().get(&connection) {
            entry.cancel.cancel();
        }
    }

    pub(super) fn contains(&self, connection: ConnectionId) -> bool {
        self.lock().contains_key(&connection)
    }

    /// Removes this copy without removing a newer copy of the same connection.
    pub(super) fn remove_failed(&self, connection: ConnectionId, dest: &Path) {
        if let Some(folder) = dest.parent() {
            let mut entries = self.lock();
            if entries
                .get(&connection)
                .is_some_and(|entry| entry.folder == folder)
            {
                entries.remove(&connection);
            }
            drop(entries);
            remove_folder(folder);
        }
    }

    /// Removes the copies of a connection.
    pub(super) fn remove(&self, connection: ConnectionId) {
        if let Some(entry) = self.lock().remove(&connection) {
            entry.cancel.cancel();
            remove_folder(&entry.folder);
        }
    }

    /// Removes the copies of each connection.
    pub(super) fn remove_all(&self) {
        for (_, entry) in self.lock().drain() {
            entry.cancel.cancel();
            remove_folder(&entry.folder);
        }
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        self.remove_all();
    }
}

impl Copies {
    fn lock(&self) -> MutexGuard<'_, HashMap<ConnectionId, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn remove_folder(folder: &Path) {
    let _ = std::fs::remove_dir_all(folder);
}

/// Removes private folders of copies that belong to this user and an ended process.
#[cfg(unix)]
pub(super) fn clean_stale() {
    clean_stale_in(&std::env::temp_dir());
}

#[cfg(unix)]
fn clean_stale_in(root: &Path) {
    use std::os::unix::fs::MetadataExt;

    let uid = rustix::process::geteuid().as_raw();
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((pid, id)) = name
            .to_str()
            .and_then(|name| name.strip_prefix(COPY_PREFIX))
            .and_then(|name| name.split_once('-'))
        else {
            continue;
        };
        let Ok(pid) = pid.parse::<i32>() else {
            continue;
        };
        if pid > 0
            && Uuid::parse_str(id).is_ok()
            && entry
                .metadata()
                .is_ok_and(|meta| meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0)
            && !alive(pid)
        {
            remove_folder(&entry.path());
        }
    }
}

#[cfg(not(unix))]
pub(super) fn clean_stale() {}

/// True when a process of this number runs. Only a Unix system can ask without a
/// lock on a file. The other systems keep each folder, and their temporary folder
/// clears it in time.
#[cfg(unix)]
fn alive(process: i32) -> bool {
    let Some(pid) = rustix::process::Pid::from_raw(process) else {
        return false;
    };
    match rustix::process::test_kill_process(pid) {
        Ok(()) => true,
        // A process that does not run answers `SRCH`. One of another user answers `EPERM`,
        // and it runs.
        Err(error) => error != rustix::io::Errno::SRCH,
    }
}

#[cfg(test)]
#[test]
fn a_failed_copy_does_not_remove_its_replacement() -> std::io::Result<()> {
    let copies = Copies::default();
    let (old, cancel) = copies.start(1, "file.csv")?;
    let (new, _) = copies.start(1, "file.csv")?;
    assert!(cancel.is_cancelled());
    copies.remove_failed(1, &old);
    assert!(copies.contains(1));
    assert!(new.parent().is_some_and(Path::is_dir));
    copies.remove(1);
    assert!(!new.parent().is_some_and(Path::is_dir));
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn cleanup_uses_the_folder_name_and_preserves_live_and_public_folders() -> std::io::Result<()> {
        let root = sqln_testkit::TempDir::new("copy-cleanup");
        let dead_pid = i32::MAX;
        assert!(!alive(dead_pid));
        let folder = |pid, mode| {
            let path = root.join(format!("{COPY_PREFIX}{pid}-{}", Uuid::new_v4()));
            std::fs::create_dir(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))?;
            Ok::<_, std::io::Error>(path)
        };
        let dead = folder(dead_pid, 0o700)?;
        let live = folder(std::process::id() as i32, 0o700)?;
        let public = folder(dead_pid, 0o755)?;
        clean_stale_in(&root);
        assert!(!dead.exists());
        assert!(live.exists());
        assert!(public.exists());
        Ok(())
    }
}
