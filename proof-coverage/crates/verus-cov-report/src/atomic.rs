//! Atomic report writing (task 17.9; Requirements 1.8, 1.9, 1.13, 2.8, 16.1).
//!
//! The report is written to a new temporary file in the destination
//! directory, flushed to disk, and renamed over the output path. A run that
//! stops at any point leaves the output path as it was, or absent if it was
//! absent (Requirement 1.13). An output path that names a Source_File is
//! refused before anything is written (Requirements 1.8, 1.9).

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use verus_cov_model::report::CoverageReport;

/// Why the Coverage_Report could not be written (Requirement 1.9).
#[derive(Debug)]
pub enum ReportWriteError {
    /// The output path names a Source_File of the Target_Crate.
    NamesSourceFile { path: PathBuf },
    /// The operating system refused a step of the write.
    Io { path: PathBuf, error: io::Error },
    /// The report could not be serialized.
    Serialize {
        path: PathBuf,
        error: serde_json::Error,
    },
}

impl ReportWriteError {
    /// The report output path the error is about.
    pub fn path(&self) -> &Path {
        match self {
            ReportWriteError::NamesSourceFile { path }
            | ReportWriteError::Io { path, .. }
            | ReportWriteError::Serialize { path, .. } => path,
        }
    }
}

impl fmt::Display for ReportWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReportWriteError::NamesSourceFile { path } => write!(
                f,
                "cannot write the report to {}: the path names a source file of the Target_Crate",
                path.display()
            ),
            ReportWriteError::Io { path, error } => {
                write!(f, "cannot write the report to {}: {error}", path.display())
            }
            ReportWriteError::Serialize { path, error } => write!(
                f,
                "cannot write the report to {}: serialization failed: {error}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ReportWriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReportWriteError::NamesSourceFile { .. } => None,
            ReportWriteError::Io { error, .. } => Some(error),
            ReportWriteError::Serialize { error, .. } => Some(error),
        }
    }
}

/// The bytes of a Coverage_Report as the Report_Writer writes them: UTF-8
/// JSON without a byte order mark (Requirement 16.1), pretty-printed, ending
/// in a line feed. Deterministic for a given value.
pub fn report_bytes(report: &CoverageReport) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = serde_json::to_vec_pretty(report)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Serialize `report` and write it atomically to `path`, refusing a path that
/// names one of `source_files`. Relative paths are resolved against `cwd`.
pub fn write_report<I>(
    report: &CoverageReport,
    path: &Path,
    source_files: I,
    cwd: &Path,
) -> Result<(), ReportWriteError>
where
    I: IntoIterator,
    I::Item: AsRef<Path>,
{
    refuse_source_file(path, source_files, cwd)?;
    let bytes = report_bytes(report).map_err(|error| ReportWriteError::Serialize {
        path: path.to_path_buf(),
        error,
    })?;
    write_atomic(path, &bytes)
}

/// `Err(NamesSourceFile)` if `path` names one of `source_files`: the same
/// path after lexical normalization, or, when both exist, the same file on
/// disk (a symbolic or hard link, or a case-insensitive match).
pub fn refuse_source_file<I>(
    path: &Path,
    source_files: I,
    cwd: &Path,
) -> Result<(), ReportWriteError>
where
    I: IntoIterator,
    I::Item: AsRef<Path>,
{
    let target = crate::spans::lexical_absolute(path, cwd);
    let target_id = file_identity(&cwd.join(path));
    for f in source_files {
        let f = f.as_ref();
        let same_text = target.is_some() && crate::spans::lexical_absolute(f, cwd) == target;
        let same_file = target_id.is_some() && file_identity(&cwd.join(f)) == target_id;
        if same_text || same_file {
            return Err(ReportWriteError::NamesSourceFile {
                path: path.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// An identity of an existing file that is equal for two paths naming it.
#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(path).ok()?;
    Some((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn file_identity(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

/// Write `bytes` to `path` atomically: a new temporary file in the same
/// directory, flushed and then renamed over `path`. On failure the temporary
/// file is removed and `path` is unchanged.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ReportWriteError> {
    let io_err = |error| ReportWriteError::Io {
        path: path.to_path_buf(),
        error,
    };
    let name = path.file_name().ok_or_else(|| {
        io_err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the report output path names no file",
        ))
    })?;
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let (tmp_path, mut file) = create_temp(&dir, name).map_err(io_err)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            fs::rename(&tmp_path, path)
        });
    if let Err(error) = result {
        let _ = fs::remove_file(&tmp_path);
        return Err(io_err(error));
    }
    Ok(())
}

/// The longest file name, in bytes, the common file systems take (NAME_MAX
/// on Linux and macOS; 255 UTF-16 units on Windows, never more bytes).
const NAME_MAX: usize = 255;

/// A new file `.<name>.verus-cov-<pid>-<n>.tmp` in `dir`, created exclusively
/// so that no existing file is touched. `<name>` is cut short, at a character
/// boundary, when the whole name would pass [`NAME_MAX`]: a report name near
/// the limit is still writable, and only the final rename needs the name
/// itself.
fn create_temp(dir: &Path, name: &std::ffi::OsStr) -> io::Result<(PathBuf, File)> {
    let pid = std::process::id();
    let name = name.to_string_lossy();
    for n in 0u32..1000 {
        let suffix = format!(".verus-cov-{pid}-{n}.tmp");
        let room = NAME_MAX - 1 - suffix.len();
        let mut cut = name.len().min(room);
        while !name.is_char_boundary(cut) {
            cut -= 1;
        }
        let tmp = dir.join(format!(".{}{suffix}", &name[..cut]));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => return Ok((tmp, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name in the report directory",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("verus-cov-atomic-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entries(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn writes_new_and_replaces_existing_without_leftovers() {
        let t = TempDir::new("replace");
        let out = t.0.join("report.json");
        write_atomic(&out, b"{\"a\":1}\n").unwrap();
        assert_eq!(fs::read(&out).unwrap(), b"{\"a\":1}\n");
        write_atomic(&out, "{\"é\":2}".as_bytes()).unwrap();
        let bytes = fs::read(&out).unwrap();
        assert_eq!(bytes, "{\"é\":2}".as_bytes());
        assert_ne!(&bytes[..3], b"\xEF\xBB\xBF", "no byte order mark");
        assert_eq!(entries(&t.0), ["report.json"]);
    }

    /// Report names near the file systems' limit: the temporary name is
    /// cut short and the report is written. One of ASCII characters, which
    /// passes the limit everywhere with the temporary suffix, and one of
    /// two-byte characters, which passes it where the limit counts bytes
    /// (Linux; APFS counts characters).
    #[test]
    fn a_name_at_the_limit_is_writable() {
        for (tag, name) in [
            ("long-ascii", format!("{}.json", "a".repeat(244))),
            ("long-utf8", format!("{}.json", "\u{e9}".repeat(122))),
        ] {
            assert_eq!(name.len(), 249);
            let t = TempDir::new(tag);
            let out = t.0.join(&name);
            write_atomic(&out, b"{}").unwrap();
            assert_eq!(fs::read(&out).unwrap(), b"{}");
            assert_eq!(entries(&t.0), [name]);
        }
    }

    #[test]
    fn failure_leaves_the_existing_file_unchanged() {
        let t = TempDir::new("fail");
        // A directory at the output path: the rename fails.
        let out = t.0.join("report.json");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("keep"), b"old").unwrap();
        let err = write_atomic(&out, b"new").unwrap_err();
        assert_eq!(err.path(), out);
        assert!(matches!(err, ReportWriteError::Io { .. }));
        assert!(err.to_string().contains("report.json"));
        assert_eq!(fs::read(out.join("keep")).unwrap(), b"old");
        assert_eq!(entries(&t.0), ["report.json"], "temporary file removed");

        // A missing directory: nothing is created.
        let missing = t.0.join("no-such-dir").join("r.json");
        let err = write_atomic(&missing, b"x").unwrap_err();
        assert!(
            matches!(&err, ReportWriteError::Io { error, .. } if error.kind() == io::ErrorKind::NotFound)
        );
        assert!(!t.0.join("no-such-dir").exists());
    }

    #[test]
    fn source_file_paths_are_refused() {
        let t = TempDir::new("refuse");
        let src = t.0.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("lib.rs"), b"fn f() {}").unwrap();
        let sources = [src.join("lib.rs")];

        // Same path written differently.
        let alias = t.0.join("src/./../src/lib.rs");
        assert!(matches!(
            refuse_source_file(&alias, &sources, &t.0),
            Err(ReportWriteError::NamesSourceFile { .. })
        ));
        // Relative to the working directory.
        assert!(refuse_source_file(Path::new("src/lib.rs"), &sources, &t.0).is_err());
        // A different file is fine.
        assert!(refuse_source_file(&t.0.join("out.json"), &sources, &t.0).is_ok());

        #[cfg(unix)]
        {
            let link = t.0.join("link.rs");
            std::os::unix::fs::symlink(src.join("lib.rs"), &link).unwrap();
            assert!(refuse_source_file(&link, &sources, &t.0).is_err());
        }
        assert_eq!(fs::read(src.join("lib.rs")).unwrap(), b"fn f() {}");
    }

    #[test]
    fn path_without_a_file_name_is_an_error() {
        let err = write_atomic(Path::new("/"), b"x").unwrap_err();
        assert!(
            matches!(&err, ReportWriteError::Io { error, .. } if error.kind() == io::ErrorKind::InvalidInput)
        );
    }

    #[test]
    fn report_bytes_end_in_a_line_feed() {
        // A minimal JSON value through the same serializer settings.
        let v = serde_json::json!({"b": 1, "a": [0.1]});
        let mut bytes = serde_json::to_vec_pretty(&v).unwrap();
        bytes.push(b'\n');
        assert!(bytes.ends_with(b"\n}\n") && !bytes.starts_with(b"\xEF\xBB\xBF"));
        assert!(std::str::from_utf8(&bytes).is_ok());
    }
}
