// Pure policy shared by Windows scanning/deletion and portable tests.
use std::{
    path::Path,
    time::{Duration, SystemTime},
};
const MINIMUM_AGE: Duration = Duration::from_secs(7 * 86400);
pub fn old_enough(modified: Option<SystemTime>, now: SystemTime) -> bool {
    modified
        .and_then(|t| now.duration_since(t).ok())
        .is_some_and(|d| d >= MINIMUM_AGE)
}
pub fn temporary_name(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("tmp") || s.eq_ignore_ascii_case("temp"))
}
fn hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn http_cache_name(path: &Path) -> bool {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    name == "index"
        || name
            .strip_prefix("data_")
            .is_some_and(|s| s.len() == 1 && s.bytes().all(|b| b.is_ascii_digit()))
        || name
            .strip_prefix("f_")
            .is_some_and(|s| s.len() == 6 && hex(s))
        || name
            .rsplit_once('_')
            .is_some_and(|(s, end)| s.len() == 16 && hex(s) && matches!(end, "0" | "1" | "s"))
}
pub fn in_root(path: &Path, root: &Path) -> bool {
    path.is_absolute()
        && root.is_absolute()
        && path != root
        && path.starts_with(root)
        && !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}
pub fn unchanged(old: (u64, u64, u64), new: (u64, u64, u64)) -> bool {
    old == new
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_temp_extensions() {
        assert!(temporary_name(Path::new("old.TMP")));
        assert!(temporary_name(Path::new("old.temp")));
        for n in [
            "report.docx",
            "passwords.csv",
            "notes.txt",
            "archive.zip",
            "photo.jpg",
            "database.sqlite",
        ] {
            assert!(!temporary_name(Path::new(n)))
        }
    }
    #[test]
    fn browser_allowlist() {
        for n in [
            "index",
            "data_0",
            "f_00001a",
            "b7a649d0953c51a0_0",
            "b7a649d0953c51a0_s",
        ] {
            assert!(http_cache_name(Path::new(n)))
        }
        for n in [
            "Login Data",
            "Cookies",
            "History",
            "Web Data",
            "f_private.docx",
            "my_notes_0",
            "data_saved.txt",
            "Bookmarks",
            "passwords.csv",
        ] {
            assert!(!http_cache_name(Path::new(n)))
        }
    }
    #[test]
    fn age_boundary() {
        let now = SystemTime::now();
        assert!(old_enough(Some(now - MINIMUM_AGE), now));
        assert!(!old_enough(
            Some(now - MINIMUM_AGE + Duration::from_secs(1)),
            now
        ));
        assert!(!old_enough(Some(now + Duration::from_secs(1)), now));
        assert!(!old_enough(None, now))
    }
    #[test]
    fn exact_root_and_traversal() {
        let root = std::env::temp_dir().join("fixable-policy");
        assert!(in_root(&root.join("safe.tmp"), &root));
        assert!(!in_root(&root, &root));
        assert!(!in_root(&root.join("..").join("outside.tmp"), &root));
        assert!(!in_root(
            &root.with_file_name("fixable-policy-other").join("x.tmp"),
            &root
        ))
    }
    #[test]
    fn identity_changes_are_detected() {
        assert!(unchanged((10, 20, 30), (10, 20, 30)));
        assert!(!unchanged((10, 20, 30), (11, 20, 30)));
        assert!(!unchanged((10, 20, 30), (10, 21, 30)));
        assert!(!unchanged((10, 20, 30), (10, 20, 31)))
    }
}
