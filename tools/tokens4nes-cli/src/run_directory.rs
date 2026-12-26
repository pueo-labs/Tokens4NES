use std::fs;
use std::path::{Path, PathBuf};

/// A directory claimed atomically for this invocation. Drop only removes the
/// directory we successfully created, including after a child fails to start.
pub(crate) struct RunDirectory(pub(crate) PathBuf);

impl RunDirectory {
    pub(crate) fn create(parent: &Path) -> Result<Self, String> {
        let parent = parent.canonicalize().map_err(|e| format!(
            "Cannot establish run directory in {}: {e}. Build the ROMs first and use a writable build directory.",
            parent.display()
        ))?;
        // A sibling with an old PID may contain a deliberately retained rollback
        // backup or someone else's files. Only Drop cleans our own directory.
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
            builder
        };
        // Do not reuse a sibling while another thread is finishing its
        // deletion. Windows can report AccessDenied during that interval.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        for _ in 0..1024 {
            let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = parent.join(format!("private-run-{}-{sequence}", std::process::id()));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(format!(
                        "Cannot create private run directory in {}: {err}",
                        parent.display()
                    ));
                }
            }
        }
        Err(format!(
            "No private run directory slot available in {}",
            parent.display()
        ))
    }
}


impl Drop for RunDirectory {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!(
                "Could not clean private run directory {}: {err}",
                self.0.display()
            );
        }
    }
}

#[cfg(windows)]
const LOCK_NAME: &str = ".tokens4nes-publish.lock";

#[cfg(windows)]
fn publication_handle(parent: &Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // Windows cannot lock a directory as an ordinary file. Keep a stable
    // sidecar across invocations so a waiter always locks the same file.
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(3) // FILE_SHARE_READ | FILE_SHARE_WRITE, never delete
        .custom_flags(0x0020_0000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(parent.join(LOCK_NAME))
}

#[cfg(not(windows))]
fn publication_handle(parent: &Path) -> std::io::Result<fs::File> {
    fs::File::open(parent)
}

// Stage each output on its destination filesystem. Preserve the previous set
// on a publish error, including errors encountered while preparing a preview.
// A protected input may be one file or a directory whose direct children are inputs.
pub(crate) fn publish(
    files: &[(&Path, &Path)],
    replace: bool,
    source: Option<&Path>,
) -> Result<(), String> {
    use std::collections::BTreeSet;

    let source = source
        .map(Path::canonicalize)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut destinations = BTreeSet::new();
    let mut staged = Vec::new();
    let mut parents = BTreeSet::new();
    for &(input, output) in files {
        let name = output.file_name().ok_or("output requires a filename")?;
        #[cfg(windows)]
        if name.eq_ignore_ascii_case(LOCK_NAME) {
            return Err(format!("reserved publication lock: {}", output.display()));
        }
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let parent = parent.canonicalize().map_err(|e| e.to_string())?;
        let destination = parent.join(name);
        if source.as_ref() == Some(&destination) {
            return Err(format!(
                "output would replace its source: {}",
                output.display()
            ));
        }
        if source.as_ref() == Some(&parent) || !destinations.insert(destination.clone()) {
            return Err(format!(
                "choose distinct outputs outside the cartridge source directory: {}",
                output.display()
            ));
        }
        let temp = RunDirectory::create(&parent)?;
        fs::copy(input, temp.0.join("new"))
            .map_err(|e| format!("stage {}: {e}", output.display()))?;
        parents.insert(parent);
        staged.push((temp, destination));
    }
    // Competing verifiers may publish to the same directory. Acquire directory
    // locks in path order, including when the capture lives on another volume.
    let mut locks = Vec::new();
    for parent in parents {
        let lock = publication_handle(&parent).map_err(|e| format!("open publication lock in {}: {e}", parent.display()))?;
        lock.lock()
            .map_err(|e| format!("lock {}: {e}", parent.display()))?;
        locks.push(lock);
    }
    for (temp, dest) in &staged {
        match fs::symlink_metadata(dest) {
            Ok(_) if !replace => return Err(format!("refusing to overwrite {}", dest.display())),
            Ok(meta) if meta.is_file() => {
                fs::hard_link(dest, temp.0.join("previous"))
                    .map_err(|e| format!("preserve {}: {e}", dest.display()))?;
            }
            Ok(_) => return Err(format!("output is not a regular file: {}", dest.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    commit_staged(staged, replace)
}

fn commit_staged(mut staged: Vec<(RunDirectory, PathBuf)>, replace: bool) -> Result<(), String> {
    for index in 0..staged.len() {
        let (temp, dest) = &staged[index];
        let next = temp.0.join("new");
        let result = if replace {
            fs::rename(next, dest)
        } else {
            fs::hard_link(next, dest)
        };
        if let Err(err) = result {
            let mut message = format!("publish {}: {err}", dest.display());
            for (previous, published) in staged.drain(..index).rev() {
                let backup = previous.0.join("previous");
                let result = if backup.exists() {
                    fs::rename(&backup, &published)
                } else {
                    fs::remove_file(&published)
                };
                if let Err(e) = result {
                    message.push_str(&format!(
                        "; restore {}: {e}, retained {}",
                        published.display(),
                        previous.0.display()
                    ));
                    std::mem::forget(previous);
                }
            }
            return Err(message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leave_unowned_directories_and_retained_backups_alone() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let old = scratch.0.join("private-run-4294967295-0");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("previous"), "backup").unwrap();
        let current = RunDirectory::create(&scratch.0).unwrap();
        let path = current.0.clone();
        drop(current);
        assert!(!path.exists());
        assert_eq!(fs::read(old.join("previous")).unwrap(), b"backup");
    }

    #[test]
    fn successive_runs_in_one_process_use_distinct_paths() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let first = RunDirectory::create(&scratch.0).unwrap().0.clone();
        let second = RunDirectory::create(&scratch.0).unwrap();
        assert_ne!(first, second.0);
    }

    #[test]
    fn rollback_restores_committed_files_and_respects_a_late_creator() {
        for replace in [false, true] {
            let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
            let first = scratch.0.join("first");
            let second = scratch.0.join("second");
            let a = RunDirectory::create(&scratch.0).unwrap();
            let b = RunDirectory::create(&scratch.0).unwrap();
            fs::write(a.0.join("new"), "updated").unwrap();
            if replace {
                fs::write(&first, "original").unwrap();
                fs::hard_link(&first, a.0.join("previous")).unwrap();
                // The second staged file is missing after preflight.
            } else {
                fs::write(b.0.join("new"), "ours").unwrap();
                fs::write(&second, "another writer").unwrap();
            }
            assert!(commit_staged(vec![(a, first.clone()), (b, second.clone())], replace).is_err());
            if replace {
                assert_eq!(fs::read(&first).unwrap(), b"original");
            } else {
                assert!(!first.exists());
                assert_eq!(fs::read(second).unwrap(), b"another writer");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn competing_publishers_share_one_reserved_lock() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let first = publication_handle(&scratch.0).unwrap();
        let second = publication_handle(&scratch.0).unwrap();
        first.lock().unwrap();
        assert!(matches!(second.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        drop(first);
        second.try_lock().unwrap();
        let input = scratch.0.join("input");
        fs::write(&input, "abc").unwrap();
        let reserved = scratch.0.join(LOCK_NAME.to_ascii_uppercase());
        assert!(publish(&[(&input, &reserved)], true, None).is_err());
    }

    #[test]
    fn publishing_a_gallery_preserves_the_input_and_earlier_outputs() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let model = scratch.0.join("field-cat.png");
        let preview = scratch.0.join("field-pair.png");
        let staged = scratch.0.join("staged");
        fs::write(&model, "original decoder").unwrap();
        fs::write(&preview, "previous picture").unwrap();
        fs::write(&staged, "new picture").unwrap();
        let alias = scratch.0.join(".").join("field-cat.png");
        let files = [(staged.as_path(), preview.as_path()), (&staged, &alias)];
        assert!(publish(&files, true, Some(&model)).is_err());
        assert_eq!(fs::read(&model).unwrap(), b"original decoder");
        assert_eq!(fs::read(&preview).unwrap(), b"previous picture");
        publish(&files[..1], true, Some(&model)).unwrap();
        assert_eq!(fs::read(preview).unwrap(), b"new picture");
    }

    #[test]
    fn failed_publication_preserves_the_previous_set() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let root = &scratch.0;
        let input = root.join("new");
        let rom = root.join("rom");
        let map = root.join("map");
        fs::write(&input, "updated").unwrap();
        fs::write(&rom, "previous ROM").unwrap();
        fs::create_dir(&map).unwrap();
        let files = [
            (input.as_path(), rom.as_path()),
            (input.as_path(), map.as_path()),
        ];
        assert!(publish(&files, true, None).is_err());
        assert_eq!(fs::read(&rom).unwrap(), b"previous ROM");
        fs::remove_dir(&map).unwrap();
        fs::write(&map, "previous map").unwrap();
        assert!(publish(&files, false, None).is_err());
        assert_eq!(fs::read(&rom).unwrap(), b"previous ROM");
        assert_eq!(fs::read(&map).unwrap(), b"previous map");
        publish(&files, true, None).unwrap();
        assert_eq!(fs::read(&rom).unwrap(), b"updated");
        assert_eq!(fs::read(&map).unwrap(), b"updated");
    }
}
