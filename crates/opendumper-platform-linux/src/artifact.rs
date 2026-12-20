//! Safe work directories and artifact finalization.
//!
//! External tools write into an exclusive work directory, never directly into
//! the user's final location. A validated artifact is then committed without
//! overwriting an existing path. This is a pre-flight safety layer, not a
//! complete filesystem sandbox: parent-directory replacement is re-checked at
//! commit time, and remaining races are documented for Issue #9.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use opendumper_app::{OutputKind, OutputPlan};
use opendumper_core::{ErrorCode, OpenDumperError};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// An exclusively created work directory.
///
/// It is removed on drop unless [`Self::keep`] was called (for example to
/// retain partial artifacts after a failure).
#[derive(Debug)]
pub struct WorkDirectory {
    path: PathBuf,
    keep: bool,
}

impl WorkDirectory {
    /// Create an exclusive directory below `root`.
    ///
    /// # Errors
    ///
    /// Returns an error when `root` is missing or not a directory, or when no
    /// unique name can be created.
    pub fn create_in(root: impl AsRef<Path>) -> Result<Self, OpenDumperError> {
        let root = fs::canonicalize(root.as_ref()).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                OpenDumperError::new(ErrorCode::InvalidArgument, "work root does not exist")
            } else {
                OpenDumperError::from(error)
            }
        })?;
        if !fs::metadata(&root)?.is_dir() {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "work root is not a directory",
            ));
        }
        for _ in 0..64 {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let candidate = root.join(format!("opd-work-{}-{id}", std::process::id()));
            match fs::create_dir(&candidate) {
                Ok(()) => {
                    return Ok(Self {
                        path: candidate,
                        keep: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(OpenDumperError::from(error)),
            }
        }
        Err(OpenDumperError::new(
            ErrorCode::Io,
            "could not create an exclusive work directory",
        ))
    }

    /// Path of the work directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Keep the directory when dropped (partial artifacts).
    pub fn keep(&mut self) {
        self.keep = true;
    }

    /// Remove the work directory, reporting failure instead of ignoring it.
    ///
    /// The directory is kept on failure so the reported path can be inspected.
    ///
    /// # Errors
    ///
    /// Returns an error naming the remaining path when removal fails.
    pub fn cleanup(&mut self) -> Result<(), OpenDumperError> {
        let result = match fs::remove_dir_all(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(OpenDumperError::new(
                ErrorCode::Io,
                format!(
                    "could not remove the work directory {}: {error}",
                    self.path.display()
                ),
            )),
        };
        // Either there is nothing left to remove or the caller was told about
        // the failure; do not retry silently from Drop.
        self.keep = true;
        result
    }

    /// Atomically commit a validated file from the work directory.
    ///
    /// The destination must not exist. A temporary file in the destination
    /// directory is hard-linked to the final name, so the final path appears
    /// complete or not at all, and an existing path is never replaced.
    ///
    /// # Errors
    ///
    /// Returns an error on a kind mismatch, a changed parent, an existing
    /// destination, or an I/O failure. No existing destination is removed.
    pub fn commit_file(
        &self,
        source: impl AsRef<Path>,
        plan: &OutputPlan,
    ) -> Result<PathBuf, OpenDumperError> {
        if plan.kind() != OutputKind::File {
            return Err(invalid("output plan is not a file"));
        }
        let source = source.as_ref();
        if !fs::symlink_metadata(source)?.file_type().is_file() {
            return Err(invalid("source artifact is not a regular file"));
        }
        let source = self.verified_source(source)?;
        let parent = revalidate_parent(plan)?;
        let destination = plan.path();
        if fs::symlink_metadata(destination).is_ok() {
            return Err(invalid("destination already exists"));
        }

        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".opd-{}-{id}.part", std::process::id()));
        let mut input = File::open(source)?;
        // If this fails (for example a name collision), the existing file is
        // not ours and must not be removed.
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = (|| {
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            fs::hard_link(&temp, destination)?;
            File::open(&parent)?.sync_all()?;
            Ok(destination.to_path_buf())
        })();
        let _ = fs::remove_file(&temp);
        result
    }

    /// Commit a validated directory from the work directory.
    ///
    /// The destination directory is created exclusively, then populated with
    /// regular files and directories from `source`. Symlinks are rejected.
    /// On failure only the newly created destination is removed.
    ///
    /// # Errors
    ///
    /// Returns an error on a kind mismatch, a changed parent, an existing
    /// destination, a symlink, or an I/O failure.
    pub fn commit_directory(
        &self,
        source: impl AsRef<Path>,
        plan: &OutputPlan,
    ) -> Result<PathBuf, OpenDumperError> {
        if plan.kind() != OutputKind::Directory {
            return Err(invalid("output plan is not a directory"));
        }
        let source = source.as_ref();
        if !fs::symlink_metadata(source)?.file_type().is_dir() {
            return Err(invalid("source artifact is not a directory"));
        }
        let source = self.verified_source(source)?;
        revalidate_parent(plan)?;
        let destination = plan.path();
        fs::create_dir(destination).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                invalid("destination already exists")
            } else {
                OpenDumperError::from(error)
            }
        })?;
        if let Err(error) = copy_tree(&source, destination) {
            let _ = fs::remove_dir_all(destination);
            return Err(error);
        }
        Ok(destination.to_path_buf())
    }
}

impl WorkDirectory {
    fn verified_source(&self, source: &Path) -> Result<PathBuf, OpenDumperError> {
        let root = fs::canonicalize(&self.path)?;
        let source = fs::canonicalize(source)?;
        if !source.starts_with(&root) {
            return Err(invalid("source artifact is outside the work directory"));
        }
        Ok(source)
    }
}

impl Drop for WorkDirectory {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn revalidate_parent(plan: &OutputPlan) -> Result<PathBuf, OpenDumperError> {
    let parent = plan
        .path()
        .parent()
        .ok_or_else(|| invalid("destination has no parent"))?;
    let current = fs::canonicalize(parent)?;
    if current != parent {
        return Err(invalid("destination parent changed after planning"));
    }
    Ok(current)
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), OpenDumperError> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if file_type.is_symlink() {
            return Err(invalid("artifact contains a symlink"));
        }
        if file_type.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target)?;
        } else {
            return Err(invalid("artifact contains an unsupported file type"));
        }
    }
    Ok(())
}

fn invalid(message: &str) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::InvalidArgument, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_app::{OutputPolicy, OutputRequest, OverwritePolicy, plan_output};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "opd-artifact-test-{}-{name}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("scratch");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn plan(path: &Path, kind: OutputKind) -> OutputPlan {
        plan_output(
            &OutputRequest::new(path, kind),
            &OutputPolicy::new([path.parent().expect("parent").to_path_buf()]),
        )
        .expect("plan")
    }

    #[test]
    fn work_directories_are_exclusive() {
        let scratch = Scratch::new("exclusive");
        let a = WorkDirectory::create_in(scratch.path()).expect("a");
        let b = WorkDirectory::create_in(scratch.path()).expect("b");
        assert_ne!(a.path(), b.path());
    }

    #[test]
    fn work_directory_is_removed_by_default() {
        let scratch = Scratch::new("cleanup");
        let path;
        {
            let dir = WorkDirectory::create_in(scratch.path()).expect("work");
            path = dir.path().to_path_buf();
            assert!(path.is_dir());
        }
        assert!(!path.exists());
    }

    #[test]
    fn kept_work_directory_survives_partial_failure() {
        let scratch = Scratch::new("keep");
        let path;
        {
            let mut dir = WorkDirectory::create_in(scratch.path()).expect("work");
            fs::write(dir.path().join("partial.bin"), b"partial").expect("partial");
            dir.keep();
            path = dir.path().to_path_buf();
        }
        assert!(path.join("partial.bin").is_file());
    }

    #[test]
    fn commits_a_file_without_overwriting() {
        let scratch = Scratch::new("commit-file");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image.bin");
        fs::write(&source, b"payload").expect("source");
        let destination = scratch.path().join("final.bin");
        let plan = plan(&destination, OutputKind::File);
        let committed = work.commit_file(&source, &plan).expect("commit");
        assert_eq!(fs::read(&committed).expect("read"), b"payload");
        assert!(work.commit_file(&source, &plan).is_err());
        assert_eq!(fs::read(&destination).expect("read"), b"payload");
    }

    #[test]
    fn commits_a_directory_without_overwriting() {
        let scratch = Scratch::new("commit-dir");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image");
        fs::create_dir(&source).expect("source dir");
        fs::write(source.join("disc.bin"), b"payload").expect("source file");
        let destination = scratch.path().join("final");
        let plan = plan(&destination, OutputKind::Directory);
        let committed = work.commit_directory(&source, &plan).expect("commit");
        assert_eq!(
            fs::read(committed.join("disc.bin")).expect("read"),
            b"payload"
        );
        assert!(work.commit_directory(&source, &plan).is_err());
    }

    #[test]
    fn rejects_symlinks_in_directory_artifacts() {
        let scratch = Scratch::new("symlink");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image");
        fs::create_dir(&source).expect("source dir");
        std::os::unix::fs::symlink("/etc/passwd", source.join("leak")).expect("symlink");
        let destination = scratch.path().join("final");
        let plan = plan(&destination, OutputKind::Directory);
        assert!(work.commit_directory(&source, &plan).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn commit_file_rejects_symlink_source() {
        let scratch = Scratch::new("file-symlink");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let real = work.path().join("real.bin");
        fs::write(&real, b"payload").expect("real");
        let link = work.path().join("link.bin");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let destination = scratch.path().join("final.bin");
        let plan = plan(&destination, OutputKind::File);
        assert!(work.commit_file(&link, &plan).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn refuses_source_outside_the_work_directory() {
        let scratch = Scratch::new("outside-source");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let outside = scratch.path().join("outside.bin");
        fs::write(&outside, b"payload").expect("outside");
        let destination = scratch.path().join("final.bin");
        let plan = plan(&destination, OutputKind::File);
        assert!(work.commit_file(&outside, &plan).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn refuses_symlinked_directory_root() {
        let scratch = Scratch::new("dir-root-symlink");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let real = work.path().join("real");
        fs::create_dir(&real).expect("real");
        fs::write(real.join("disc.bin"), b"payload").expect("file");
        let link = work.path().join("link");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let destination = scratch.path().join("final");
        let plan = plan(&destination, OutputKind::Directory);
        assert!(work.commit_directory(&link, &plan).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn refuses_kind_mismatch_and_used_destination() {
        let scratch = Scratch::new("kinds");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source_file = work.path().join("a.bin");
        fs::write(&source_file, b"x").expect("file");
        let file_destination = scratch.path().join("existing.bin");
        fs::write(&file_destination, b"old").expect("existing");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let file_plan = plan_output(
            &OutputRequest::new(&file_destination, OutputKind::File)
                .with_overwrite(OverwritePolicy::Allow),
            &policy,
        )
        .expect("file plan");
        assert!(work.commit_file(&source_file, &file_plan).is_err());
        assert_eq!(fs::read(&file_destination).expect("read"), b"old");

        let directory_plan = plan(&scratch.path().join("d"), OutputKind::Directory);
        assert!(work.commit_file(&source_file, &directory_plan).is_err());
    }

    #[test]
    fn cleanup_removes_the_work_directory() {
        let scratch = Scratch::new("cleanup-explicit");
        let mut work = WorkDirectory::create_in(scratch.path()).expect("work");
        let path = work.path().to_path_buf();
        fs::write(path.join("disc.bin"), b"payload").expect("file");
        work.cleanup().expect("cleanup");
        assert!(!path.exists());
    }

    #[test]
    fn cleanup_failure_is_reported_with_the_remaining_path() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("cleanup-fail");
        let mut work = WorkDirectory::create_in(scratch.path()).expect("work");
        let path = work.path().to_path_buf();
        fs::write(path.join("disc.bin"), b"payload").expect("file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o500)).expect("chmod");
        let result = work.cleanup();
        if path.exists() {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("chmod back");
        }
        let Err(error) = result else {
            // root can remove a read-only directory, so the failure path is
            // not observable there.
            return;
        };
        assert!(error.message().contains(&path.display().to_string()));
        assert!(
            path.exists(),
            "the reported directory is kept for inspection"
        );
    }

    #[test]
    fn commit_directory_copies_instead_of_hard_linking() {
        use std::os::unix::fs::MetadataExt;
        let scratch = Scratch::new("hardlink-copy");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image");
        fs::create_dir(&source).expect("dir");
        let data = source.join("disc.bin");
        fs::write(&data, b"payload").expect("file");
        let alias = work.path().join("alias.bin");
        fs::hard_link(&data, &alias).expect("hard link");
        let destination = scratch.path().join("final");
        let plan = plan(&destination, OutputKind::Directory);
        work.commit_directory(&source, &plan).expect("commit");
        let committed = destination.join("disc.bin");
        assert_eq!(fs::read(&committed).expect("read"), b"payload");
        assert_ne!(
            fs::metadata(&committed).expect("meta").ino(),
            fs::metadata(&alias).expect("meta").ino(),
            "the committed artifact must not share the work inode"
        );
        drop(work);
        assert_eq!(fs::read(&committed).expect("read"), b"payload");
    }

    #[test]
    fn commit_file_refuses_destination_hard_linked_to_source() {
        let scratch = Scratch::new("hardlink-dest");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image.bin");
        fs::write(&source, b"payload").expect("source");
        let destination = scratch.path().join("final.bin");
        let plan = plan(&destination, OutputKind::File);
        // Create the destination after planning: commit must still refuse it.
        fs::hard_link(&source, &destination).expect("hard link");
        let error = work.commit_file(&source, &plan).expect_err("must refuse");
        assert!(error.message().contains("destination already exists"));
        assert_eq!(fs::read(&destination).expect("read"), b"payload");
        assert_eq!(fs::read(&source).expect("read"), b"payload");
    }

    #[test]
    fn commit_file_refuses_symlinked_destination() {
        let scratch = Scratch::new("symlink-dest");
        let work = WorkDirectory::create_in(scratch.path()).expect("work");
        let source = work.path().join("image.bin");
        fs::write(&source, b"payload").expect("source");
        let target = scratch.path().join("target.bin");
        fs::write(&target, b"original").expect("target");
        let destination = scratch.path().join("final.bin");
        let plan = plan(&destination, OutputKind::File);
        std::os::unix::fs::symlink(&target, &destination).expect("symlink");
        assert!(work.commit_file(&source, &plan).is_err());
        assert_eq!(fs::read(&target).expect("read"), b"original");
    }
}
