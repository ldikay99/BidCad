//! Paths stored in a drawing: xref paths and table data links.
//!
//! A drawing can name other files, and a drawing comes from anyone. Such a path reaches the file
//! system only through [`resolve`]: a relative path is taken from the drawing's folder, and only
//! files on this computer, or on the network share the drawing itself is on, are opened. A path
//! to another computer, a web address or a malformed path is refused ([`Refused`]); the caller
//! handles it like a missing file, with the reason in its status. Paths the user gives a command
//! (XATTACH, -XREF Path, DATALINK) are their own choice and are used as given.
//!
//! [`project_path`] is the same rule for the engine's virtual filesystem ([`crate::vfs`]), whose
//! paths are `/`-separated and rooted at the project: there a stored path may not leave the
//! project. Xrefs and LISP's `findfile`/`load` look a stored path up there (in the session's
//! `Session::vfs`) when the path the drawing names is not a mounted file or a file on disk.

use std::path::{Component, Path, PathBuf};

/// Longest stored path considered, in bytes.
pub const MAX_PATH_LEN: usize = 4096;
/// Most components in a stored path.
const MAX_COMPONENTS: usize = 256;

/// Why a path stored in a drawing is not opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The path names no file on this computer: empty, too long, with control characters, a
    /// relative path without a drawing folder to resolve it from, or a drive path of another
    /// operating system.
    Invalid,
    /// The file is on another computer (a network path or a `file:` URL with a host) that is not
    /// the share the drawing itself is on.
    Network,
    /// A web address or another URL scheme than `file:`.
    Url,
    /// The path leaves the project folder (virtual project filesystem only).
    Outside,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refused::Invalid => "the path names no file on this computer",
            Refused::Network => "the file is on another computer",
            Refused::Url => "it is a web address, not a file",
            Refused::Outside => "the path leads outside the project",
        })
    }
}

impl std::error::Error for Refused {}

/// The file to open for `stored`, a path or `file:` URL stored in the drawing saved at
/// `document` (`None` for a drawing without a file).
///
/// The result is always absolute; anything else is refused as [`Refused::Invalid`]: without a
/// document a relative path would depend on the working directory, and a Windows drive path
/// names no file on other platforms. Both separators work on every platform. `.` and `..`
/// components are resolved lexically (a drawing may name `../shared/border.dxf`).
pub fn resolve(stored: &str, document: Option<&Path>) -> Result<PathBuf, Refused> {
    let document = document.filter(|d| !d.as_os_str().is_empty());
    // The drawing's share, from the path as given (a `\\host\share` path is not absolute on
    // every platform).
    let doc_share = document.and_then(|d| unc_share(&d.to_string_lossy()));
    let document = document.map(|d| std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()));
    let stored = local_text(stored.trim())?;
    if let Some(share) = unc_share(&stored) {
        // A network path: followed only to the share the drawing is on.
        let same = doc_share.is_some_and(|d| d.eq_ignore_ascii_case(&share));
        if !same {
            return Err(Refused::Network);
        }
        return finish(PathBuf::from(native_separators(&stored)));
    }
    if is_drive_path(&stored) {
        if cfg!(windows) {
            return finish(PathBuf::from(native_separators(&stored)));
        }
        return Err(Refused::Invalid);
    }
    let p = PathBuf::from(native_separators(&stored));
    if p.is_absolute() {
        return finish(p);
    }
    if is_rooted_without_drive(&stored) {
        // `\dir\file` on Windows: rooted on the drive of the drawing.
        return Err(Refused::Invalid);
    }
    let Some(folder) = document.as_deref().and_then(Path::parent) else { return Err(Refused::Invalid) };
    finish(folder.join(p))
}

/// The project-relative path (`/`-separated, no leading `/`) of `stored`, a path stored in the
/// drawing at `document` (a project-relative path such as `plans/site.dxf`, `None` for an unsaved
/// drawing), for the virtual project filesystem. A relative path is taken from the drawing's
/// folder, a path starting with `/` from the project root; network paths, drive paths and URLs
/// are refused, and so is a path that climbs above the project root.
pub fn project_path(stored: &str, document: Option<&str>) -> Result<String, Refused> {
    let stored = local_text(stored.trim())?;
    if unc_share(&stored).is_some() {
        return Err(Refused::Network);
    }
    if is_drive_path(&stored) {
        return Err(Refused::Invalid);
    }
    let stored = stored.replace('\\', "/");
    if !stored.starts_with('/') {
        let Some(doc) = document else { return Err(Refused::Invalid) };
        let doc = doc.trim().replace('\\', "/");
        let mut folder: Vec<String> = Vec::new();
        push_components(&mut folder, &doc)?;
        folder.pop(); // the drawing's own file name
        return project_join(folder, &stored);
    }
    project_join(Vec::new(), &stored)
}

/// `stored` (`/`-separated) resolved from the project folder `base`.
fn project_join(mut base: Vec<String>, stored: &str) -> Result<String, Refused> {
    push_components(&mut base, stored)?;
    if base.is_empty() {
        return Err(Refused::Invalid);
    }
    Ok(base.join("/"))
}

/// Apply the components of `path` to `out`: `.` and empty ones are skipped, `..` pops one (and
/// is refused at the root).
fn push_components(out: &mut Vec<String>, path: &str) -> Result<(), Refused> {
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if out.pop().is_none() {
                    return Err(Refused::Outside);
                }
            }
            c => {
                if out.len() >= MAX_COMPONENTS {
                    return Err(Refused::Invalid);
                }
                out.push(c.to_string());
            }
        }
    }
    Ok(())
}

/// The path text of `stored`: a plain path as is, a `file:` URL decoded to a path (its host kept
/// as a network path `//host/...`). Other URLs and malformed text are refused.
fn local_text(stored: &str) -> Result<String, Refused> {
    if stored.is_empty() || stored.len() > MAX_PATH_LEN || stored.chars().any(char::is_control) {
        return Err(Refused::Invalid);
    }
    if let Some(rest) = strip_prefix_ignore_case(stored, "file:") {
        let decoded = percent_decode(rest)?;
        if decoded.chars().any(char::is_control) {
            return Err(Refused::Invalid);
        }
        let Some(after) = decoded.strip_prefix("//") else {
            // `file:/x/y` or `file:x`: a local path.
            return Ok(decoded);
        };
        let (host, path) = after.split_once('/').unwrap_or((after, ""));
        if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
            // `file:///C:/x` names the drive path `C:/x`.
            let local = format!("/{path}");
            return Ok(if is_drive_path(path) { path.to_string() } else { local });
        }
        return Ok(format!("//{host}/{path}"));
    }
    if has_url_scheme(stored) {
        return Err(Refused::Url);
    }
    // Windows device and verbatim paths: `\\?\C:\x` is a local drive path, `\\?\UNC\h\s` a
    // network one; `\\.\` names devices, never files.
    let unified = stored.replace('/', "\\");
    if let Some(rest) = unified.strip_prefix("\\\\?\\") {
        if let Some(unc) = strip_prefix_ignore_case(rest, "UNC\\") {
            return Ok(format!("\\\\{unc}"));
        }
        return Ok(rest.to_string());
    }
    if unified.starts_with("\\\\.\\") {
        return Err(Refused::Invalid);
    }
    Ok(stored.to_string())
}

/// `host/share` (lower-case comparison is left to the caller) of a network path `\\host\share\..`
/// or `//host/share/..`; `None` for other paths.
fn unc_share(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    let rest = p.strip_prefix("//")?;
    if rest.starts_with('/') {
        return None;
    }
    let mut it = rest.split('/');
    let host = it.next().filter(|h| !h.is_empty())?;
    let share = it.next().unwrap_or("");
    Some(format!("{host}/{share}"))
}

/// `C:\..`, `C:/..` or a bare `C:` drive reference.
fn is_drive_path(p: &str) -> bool {
    let mut it = p.chars();
    matches!((it.next(), it.next()), (Some(d), Some(':')) if d.is_ascii_alphabetic())
}

/// A Windows path rooted on the current drive (`\dir`), which names no definite file.
fn is_rooted_without_drive(p: &str) -> bool {
    cfg!(windows) && (p.starts_with('\\') || p.starts_with('/')) && !p.starts_with("\\\\") && !p.starts_with("//")
}

/// A URL with a scheme other than a drive letter (`http:`, `ftp:`, `data:`, ...).
fn has_url_scheme(p: &str) -> bool {
    let Some((scheme, _)) = p.split_once(':') else { return false };
    scheme.len() >= 2
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| s.get(prefix.len()..)).flatten()
}

/// `%XX` escapes of a URL decoded as UTF-8.
fn percent_decode(s: &str) -> Result<String, Refused> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            let Some(v) = hex else { return Err(Refused::Invalid) };
            out.push(v);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| Refused::Invalid)
}

/// Both separators as the platform's.
fn native_separators(p: &str) -> String {
    if cfg!(windows) { p.replace('/', "\\") } else { p.replace('\\', "/") }
}

/// Resolve `.` and `..` lexically; the result must be absolute.
fn finish(p: PathBuf) -> Result<PathBuf, Refused> {
    let mut out = PathBuf::new();
    let mut count = 0usize;
    for c in p.components() {
        count += 1;
        if count > MAX_COMPONENTS {
            return Err(Refused::Invalid);
        }
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                // Never above the root (or the share): `/..` is `/`.
                if out.parent().is_some() {
                    out.pop();
                }
            }
            other => out.push(other),
        }
    }
    // An absolute path that names a file, not just a root.
    let names_file = out.components().any(|c| matches!(c, Component::Normal(_)));
    if out.is_absolute() && names_file { Ok(out) } else { Err(Refused::Invalid) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_resolve_beside_the_drawing_and_other_computers_are_refused() {
        let doc = std::env::temp_dir().join("plans").join("host.dxf");
        assert_eq!(resolve("parts/a.dxf", Some(&doc)), Ok(std::env::temp_dir().join("plans").join("parts").join("a.dxf")));
        assert_eq!(resolve("a.dxf", None), Err(Refused::Invalid));
        assert_eq!(resolve(r"\\192.0.2.1\share\a.dxf", Some(&doc)), Err(Refused::Network));
        assert_eq!(resolve("file://192.0.2.1/s/a.dxf", Some(&doc)), Err(Refused::Network));
        assert_eq!(resolve("//192.0.2.1/s/a.dxf", None), Err(Refused::Network));
    }

    #[test]
    fn both_separators_and_parent_folders_work() {
        let doc = std::env::temp_dir().join("proj").join("plans").join("host.dxf");
        let want = std::env::temp_dir().join("proj").join("shared").join("border.dxf");
        assert_eq!(resolve("../shared/border.dxf", Some(&doc)), Ok(want.clone()));
        assert_eq!(resolve(r"..\shared\border.dxf", Some(&doc)), Ok(want.clone()));
        assert_eq!(resolve("./../shared/./border.dxf", Some(&doc)), Ok(want));
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_paths_and_file_urls() {
        let doc = Path::new("/home/u/plans/host.dxf");
        assert_eq!(resolve("/srv/x.dxf", Some(doc)), Ok(PathBuf::from("/srv/x.dxf")));
        assert_eq!(resolve("  /srv/x.dxf  ", None), Ok(PathBuf::from("/srv/x.dxf")));
        assert_eq!(resolve("file:///srv/a%20b.dxf", None), Ok(PathBuf::from("/srv/a b.dxf")));
        assert_eq!(resolve("FILE://localhost/srv/x.dxf", None), Ok(PathBuf::from("/srv/x.dxf")));
        // A drive path of another operating system names no file here.
        assert_eq!(resolve(r"C:\jobs\site.dwg", Some(doc)), Err(Refused::Invalid));
        assert_eq!(resolve("file:///C:/jobs/site.dwg", Some(doc)), Err(Refused::Invalid));
        // Never above the root.
        assert_eq!(resolve("/../../etc/x.dxf", None), Ok(PathBuf::from("/etc/x.dxf")));
    }

    #[test]
    fn the_drawings_own_share_is_followed() {
        let doc = Path::new(r"\\Server\Projects\plans\host.dxf");
        let doc_unix = Path::new("//Server/Projects/plans/host.dxf");
        for d in [doc, doc_unix] {
            assert!(resolve(r"\\server\projects\parts\a.dxf", Some(d)).is_ok(), "{d:?}");
            assert!(resolve("file://server/projects/parts/a.dxf", Some(d)).is_ok(), "{d:?}");
            assert_eq!(resolve(r"\\server\other\a.dxf", Some(d)), Err(Refused::Network));
            assert_eq!(resolve(r"\\elsewhere\projects\a.dxf", Some(d)), Err(Refused::Network));
        }
        assert_eq!(resolve(r"\\?\UNC\192.0.2.1\s\a.dxf", None), Err(Refused::Network));
    }

    #[test]
    fn hostile_paths_are_refused() {
        let doc = std::env::temp_dir().join("plans").join("host.dxf");
        for (p, want) in [
            ("", Refused::Invalid),
            ("   ", Refused::Invalid),
            ("a\0b.dxf", Refused::Invalid),
            ("a\nb.dxf", Refused::Invalid),
            ("http://example.com/a.dxf", Refused::Url),
            ("https://example.com/a.dxf", Refused::Url),
            ("data:text/plain,hi", Refused::Url),
            ("file:///a%ZZ.dxf", Refused::Invalid),
            ("file:///a%FF.dxf", Refused::Invalid),
            ("file:///a%00.dxf", Refused::Invalid),
            (r"\\.\PhysicalDrive0", Refused::Invalid),
            ("//", Refused::Invalid),
        ] {
            assert_eq!(resolve(p, Some(&doc)), Err(want), "{p:?}");
        }
        let long = "a/".repeat(MAX_PATH_LEN);
        assert_eq!(resolve(&long, Some(&doc)), Err(Refused::Invalid));
        let deep = "a/".repeat(MAX_COMPONENTS + 10);
        assert_eq!(resolve(&deep, Some(&doc)), Err(Refused::Invalid));
        assert_eq!(resolve("a.dxf", Some(Path::new(""))), Err(Refused::Invalid));
        // Refusals read as the end of "<path>: not opened, ...".
        assert_eq!(Refused::Network.to_string(), "the file is on another computer");
    }

    #[test]
    fn project_paths_stay_inside_the_project() {
        assert_eq!(project_path("parts/a.dxf", Some("plans/host.dxf")), Ok("plans/parts/a.dxf".into()));
        assert_eq!(project_path(r"..\shared\b.dxf", Some("plans/host.dxf")), Ok("shared/b.dxf".into()));
        assert_eq!(project_path("/lib/c.dxf", Some("plans/host.dxf")), Ok("lib/c.dxf".into()));
        assert_eq!(project_path("/lib/c.dxf", None), Ok("lib/c.dxf".into()));
        assert_eq!(project_path("file:///lib/c.dxf", None), Ok("lib/c.dxf".into()));
        assert_eq!(project_path("c.dxf", Some("host.dxf")), Ok("c.dxf".into()));
        assert_eq!(project_path("../../etc/passwd", Some("plans/host.dxf")), Err(Refused::Outside));
        assert_eq!(project_path("/../x.dxf", None), Err(Refused::Outside));
        assert_eq!(project_path("a.dxf", None), Err(Refused::Invalid));
        assert_eq!(project_path("/", None), Err(Refused::Invalid));
        assert_eq!(project_path(r"C:\x.dxf", Some("host.dxf")), Err(Refused::Invalid));
        assert_eq!(project_path(r"\\h\s\x.dxf", Some("host.dxf")), Err(Refused::Network));
        assert_eq!(project_path("https://example.com/x.dxf", Some("host.dxf")), Err(Refused::Url));
        assert_eq!(project_path("plans/../..", Some("host.dxf")), Err(Refused::Outside));
    }
}
