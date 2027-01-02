//! Files inside one project, and nothing outside it.
//!
//! Project files name other files. Those names come from someone else, so a
//! name may not leave the project: not with `..`, not with a full path and not
//! through a link. Names use `/` and work the same on every system.
//!
//! This protects against a project that points somewhere it should not. It
//! does not protect against another program swapping folders while we work.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The largest project file [`Project::read`] takes.
pub const MAX_BYTES: u64 = 64 << 20;

/// A project folder.
#[derive(Clone, Debug)]
pub struct Project {
    root: PathBuf,
    /// The same folder with every link followed.
    real: PathBuf,
}

impl Project {
    pub fn open(root: &Path) -> Result<Self, String> {
        let problem = |e: io::Error| format!("cannot open {}: {e}", root.display());
        let real = root.canonicalize().map_err(problem)?;
        if !real.is_dir() {
            return Err(format!("{} is not a folder", root.display()));
        }
        Ok(Self {
            root: std::path::absolute(root).map_err(problem)?,
            real,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The full path of `name`, which may or may not exist yet.
    pub fn path(&self, name: &str) -> Result<PathBuf, String> {
        check_name(name)?;
        let mut path = self.root.clone();
        for part in name.split('/') {
            path.push(part);
            // Follow links one step at a time, so that a link is judged before
            // anything beyond it is touched.
            match fs::symlink_metadata(&path) {
                Ok(_) => match path.canonicalize() {
                    Ok(real) if real.starts_with(&self.real) => {}
                    Ok(_) => return Err(format!("{name} leaves the project through a link")),
                    Err(e) => return Err(format!("cannot follow {name}: {e}")),
                },
                // Nothing here yet, so nothing below it can be a link.
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot open {name}: {e}")),
            }
        }
        Ok(path)
    }

    /// Read a whole file, up to [`MAX_BYTES`].
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let path = self.path(name)?;
        let problem = |e: io::Error| format!("cannot read {name}: {e}");
        // Opening a pipe or a device could wait forever, so look first.
        if !fs::metadata(&path).map_err(problem)?.is_file() {
            return Err(format!("{name} is not a file"));
        }
        let mut bytes = Vec::new();
        let file = File::open(&path).map_err(problem)?;
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(problem)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("{name} is larger than {MAX_BYTES} bytes"));
        }
        Ok(bytes)
    }

    /// Read a whole UTF-8 text file.
    pub fn read_text(&self, name: &str) -> Result<String, String> {
        String::from_utf8(self.read(name)?).map_err(|_| format!("{name} is not UTF-8 text"))
    }

    /// Write one file whole or not at all, even if this program is stopped
    /// half way. Missing folders are made.
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.write_all(&[(name, bytes)])
    }

    /// Write several files. All of them are on the disk itself under other names
    /// before the first one takes its place, so neither a full disk nor a power
    /// cut leaves half a file, or loses a copy that was made just before.
    pub fn write_all(&self, files: &[(&str, &[u8])]) -> Result<(), String> {
        let mut ready = Vec::new();
        for (name, bytes) in files {
            let path = self.path(name)?;
            if path.is_dir() {
                return Err(format!("{name} is a folder"));
            }
            // A link stays, and the file it leads to is replaced. `path` has
            // seen that it is in the project.
            let linked = fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink());
            let path = match linked.then(|| path.canonicalize()) {
                Some(real) => real.map_err(|e| format!("cannot follow {name}: {e}"))?,
                None => path,
            };
            let folder = path.parent().unwrap_or(&self.root);
            let waiting = fs::create_dir_all(folder)
                .and_then(|()| Waiting::write(folder, bytes))
                .map_err(|e| format!("cannot write {name}: {e}"))?;
            ready.push((name, waiting, path));
        }
        let mut folders = BTreeSet::new();
        for (name, waiting, path) in ready {
            fs::rename(&waiting.0, &path).map_err(|e| format!("cannot replace {name}: {e}"))?;
            folders.extend(path.parent().map(Path::to_path_buf));
        }
        // The new names have to last as well. Not every system can promise
        // that for a folder, and the files are whole either way.
        for folder in folders {
            let _ = File::open(folder).and_then(|folder| folder.sync_all());
        }
        Ok(())
    }
}

/// A finished file under a temporary name. Dropping it removes what is left.
struct Waiting(PathBuf);

impl Waiting {
    fn write(folder: &Path, bytes: &[u8]) -> io::Result<Self> {
        let (waiting, mut file) = unused(
            |name| folder.join(format!(".{name}.tmp")),
            |path| File::create_new(path),
        )?;
        let waiting = Self(waiting);
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(waiting)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A private temporary folder, removed when dropped.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Result<Self, String> {
        let base = std::env::temp_dir();
        unused(|name| base.join(name), private_folder)
            .map(|(path, ())| Self(path))
            .map_err(|e| format!("cannot make a folder in {}: {e}", base.display()))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn private_folder(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(path);
    #[cfg(not(unix))]
    fs::create_dir(path)
}

/// Make something under a name that nothing uses yet.
fn unused<T>(
    path: impl Fn(&str) -> PathBuf,
    make: impl Fn(&Path) -> io::Result<T>,
) -> io::Result<(PathBuf, T)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = path(&format!("t4-{}-{number}", std::process::id()));
        match make(&path) {
            // Left behind by a process that had our number before us.
            Err(e) if e.kind() == ErrorKind::AlreadyExists && number < 10_000 => {}
            result => return result.map(|made| (path, made)),
        }
    }
}

/// Refuse a name that is not a plain relative path on every system.
fn check_name(name: &str) -> Result<(), String> {
    let refuse = |why: &str| Err(format!("{name:?} {why}"));
    if name.is_empty() {
        return Err("a file name is missing".into());
    }
    if name.contains('\\') {
        return refuse("must use / between folders");
    }
    if name.starts_with('/') || name.contains(':') {
        return refuse("must be a path inside the project");
    }
    if name.contains(|c: char| c.is_control() || "<>\"|?*".contains(c)) {
        return refuse("has a character that some systems do not allow in file names");
    }
    for part in name.split('/') {
        match part {
            "" | "." => return refuse("has an empty step"),
            ".." => return refuse("leaves the project"),
            _ => {}
        }
        if part.ends_with(['.', ' ']) {
            return refuse("has a step that ends in a dot or a space");
        }
        let stem = part.split('.').next().unwrap_or_default();
        let device = ["CON", "PRN", "AUX", "NUL"]
            .iter()
            .any(|d| stem.eq_ignore_ascii_case(d));
        let port = stem.len() == 4
            && stem.is_ascii()
            && ["COM", "LPT"]
                .iter()
                .any(|d| stem[..3].eq_ignore_ascii_case(d))
            && stem.as_bytes()[3].is_ascii_digit();
        if device || port {
            return refuse("is a device name on Windows");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (Scratch, Project) {
        let scratch = Scratch::new().unwrap();
        fs::create_dir(scratch.path().join("game")).unwrap();
        fs::write(scratch.path().join("secret"), "outside").unwrap();
        let project = Project::open(&scratch.path().join("game")).unwrap();
        (scratch, project)
    }

    #[test]
    fn writes_whole_files_and_reads_them_back() {
        let (_scratch, project) = project();
        project.write("art/tiles/a.bin", b"one").unwrap();
        project.write("art/tiles/a.bin", b"second").unwrap();
        assert_eq!(project.read("art/tiles/a.bin").unwrap(), b"second");
        assert_eq!(project.read_text("art/tiles/a.bin").unwrap(), "second");
        // No temporary file stays behind.
        let folder = project.root().join("art/tiles");
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_set_changes_nothing() {
        let (_scratch, project) = project();
        project.write("a", b"old").unwrap();
        fs::create_dir(project.root().join("folder")).unwrap();
        let set: [(&str, &[u8]); 2] = [("a", b"new"), ("folder", b"x")];
        assert!(project.write_all(&set).is_err());
        assert_eq!(project.read("a").unwrap(), b"old");
        assert_eq!(fs::read_dir(project.root()).unwrap().count(), 2);
    }

    #[test]
    fn refuses_names_that_leave_or_do_not_travel() {
        let (_scratch, project) = project();
        for name in [
            "../secret",
            "art/../../secret",
            "art/../a",
            "/etc/passwd",
            "C:/a",
            "C:a",
            "\\\\server\\a",
            "..\\secret",
            "",
            ".",
            "./a",
            "a//b",
            "a/",
            "a.",
            "a /b",
            "nul",
            "art/Con.png",
            "lpt1.txt",
            "a\0b",
            "a?",
        ] {
            assert!(project.path(name).is_err(), "{name:?}");
            assert!(project.read(name).is_err(), "{name:?}");
            assert!(project.write(name, b"x").is_err(), "{name:?}");
        }
        for name in ["a", ".config", "art/console.png", "a b/c-1.txt", "com"] {
            assert!(project.path(name).is_ok(), "{name:?}");
        }
    }

    #[test]
    fn refuses_folders_and_missing_files() {
        let (_scratch, project) = project();
        fs::create_dir(project.root().join("art")).unwrap();
        assert!(project.read("art").unwrap_err().contains("not a file"));
        assert!(project.read("none").unwrap_err().contains("none"));
        assert!(project.write("art", b"x").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_out_of_the_project() {
        use std::os::unix::fs::symlink;
        let (scratch, project) = project();
        let inside = |name: &str| project.root().join(name);
        symlink(scratch.path(), inside("up")).unwrap();
        symlink(scratch.path().join("secret"), inside("file")).unwrap();
        symlink(scratch.path().join("nothing"), inside("dangling")).unwrap();
        for name in ["up", "up/secret", "up/new", "up/a/b", "file", "dangling"] {
            assert!(project.path(name).is_err(), "{name}");
            assert!(project.read(name).is_err(), "{name}");
            assert!(project.write(name, b"changed").is_err(), "{name}");
        }
        let secret = fs::read(scratch.path().join("secret")).unwrap();
        assert_eq!(secret, b"outside");
        assert!(!scratch.path().join("new").exists());
        assert!(!scratch.path().join("nothing").exists());

        // A link that stays inside is fine.
        project.write("art/a", b"1").unwrap();
        symlink("art", inside("pictures")).unwrap();
        assert_eq!(project.read("pictures/a").unwrap(), b"1");
        // Writing through it changes the file and not the link.
        symlink("art/a", inside("b")).unwrap();
        project.write("b", b"2").unwrap();
        assert!(fs::symlink_metadata(inside("b")).unwrap().is_symlink());
        assert_eq!(project.read("art/a").unwrap(), b"2");
    }

    #[test]
    fn scratch_folders_are_separate_and_removed() {
        let (a, b) = (Scratch::new().unwrap(), Scratch::new().unwrap());
        assert_ne!(a.path(), b.path());
        let path = a.path().to_path_buf();
        fs::write(path.join("x"), "x").unwrap();
        drop(a);
        assert!(!path.exists());
    }
}
