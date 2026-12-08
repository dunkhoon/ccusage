use std::{
    fmt,
    path::{Component, Path, PathBuf},
};

use ccusage_core::{Result, cli_error};

/// A folder that a workspace report sums usage under. The root is made absolute and its `.` and `..`
/// parts resolve as text. Folders compare lexically, with `/` and `\` equal, trailing separators
/// ignored, and ASCII letter case ignored on Windows. The file system is never read, so symlinks are
/// not followed.
#[derive(Clone, Debug)]
pub struct WorkspaceRoot {
    path: PathBuf,
    key: Box<[u8]>,
}

impl WorkspaceRoot {
    pub fn parse(path: &Path) -> Result<Self> {
        let absolute = std::path::absolute(path).map_err(|error| {
            cli_error(format!(
                "Failed to resolve the --workspace folder {}: {error}",
                path.display()
            ))
        })?;
        let mut path = PathBuf::new();
        for component in absolute.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    path.pop();
                }
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                    path.push(component);
                }
            }
        }
        let key = folder_key(&path.to_string_lossy()).collect();
        Ok(Self { path, key })
    }

    /// Returns whether `folder` is the root or lies below it.
    pub fn contains(&self, folder: &str) -> bool {
        if folder.is_empty() {
            return false;
        }
        let mut folder = folder_key(folder);
        self.key.iter().all(|&byte| folder.next() == Some(byte))
            && matches!(folder.next(), None | Some(b'/'))
    }
}

impl fmt::Display for WorkspaceRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.path.display().fmt(formatter)
    }
}

fn folder_key(folder: &str) -> impl Iterator<Item = u8> + '_ {
    folder
        .trim_end_matches(['/', '\\'])
        .bytes()
        .map(|byte| match byte {
            b'\\' => b'/',
            byte if cfg!(windows) => byte.to_ascii_lowercase(),
            byte => byte,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    const BASE: &str = r"D:\Work";
    #[cfg(not(windows))]
    const BASE: &str = "/work";

    #[cfg(windows)]
    const SEPARATORS: &str = r"\\";
    #[cfg(not(windows))]
    const SEPARATORS: &str = "/";

    fn root(below_base: &str) -> WorkspaceRoot {
        WorkspaceRoot::parse(Path::new(&folder(below_base))).unwrap()
    }

    fn folder(below_base: &str) -> String {
        format!("{BASE}{below_base}")
    }

    #[test]
    fn the_root_itself_is_inside() {
        assert!(root("/TR").contains(&folder("/TR")));
    }

    #[test]
    fn a_subfolder_is_inside() {
        assert!(root("/TR").contains(&folder("/TR/Trunk/Client")));
    }

    #[test]
    fn a_sibling_that_shares_the_name_prefix_is_outside() {
        let root = root("/TR");

        assert!(!root.contains(&folder("/TR2")));
        assert!(!root.contains(&folder("/TR2/Trunk")));
        assert!(!root.contains(&folder("")));
    }

    #[test]
    fn slashes_and_backslashes_compare_equal() {
        assert!(root("\\TR").contains(&folder("/TR/Trunk")));
        assert!(root("/TR").contains(&folder("\\TR\\Trunk")));
        assert!(root("/TR").contains(&folder("\\TR/Trunk\\Client")));
    }

    #[test]
    fn trailing_separators_are_ignored() {
        assert!(root("/TR/").contains(&folder("/TR")));
        assert!(root("/TR").contains(&folder("/TR\\")));
        assert!(root("/TR\\").contains(&folder("/TR/Trunk/")));
    }

    #[test]
    fn an_empty_folder_is_never_inside() {
        let tr = folder("/TR");
        for root in [SEPARATORS, tr.as_str()] {
            let root = WorkspaceRoot::parse(Path::new(root)).unwrap();

            assert!(!root.contains(""), "{root}");
        }
    }

    #[test]
    fn a_root_of_separators_contains_the_folders_below_it() {
        let root = WorkspaceRoot::parse(Path::new(SEPARATORS)).unwrap();

        assert!(root.contains(SEPARATORS));
        assert!(root.contains(&format!("{SEPARATORS}home/x")));
    }

    #[test]
    fn dot_and_dot_dot_in_the_root_resolve_as_text() {
        for (spelling, resolved) in [
            ("/TT/../TR", "/TR"),
            ("/TR/./Client/..", "/TR"),
            ("/TR/../../..", "/.."),
        ] {
            assert_eq!(
                root(spelling).to_string(),
                root(resolved).to_string(),
                "{spelling}"
            );
        }
        assert!(root("/TT/../TR").contains(&folder("/TR/Client")));
        assert!(!root("/TT/../TR").contains(&folder("/TT")));
    }

    #[test]
    fn letter_case_is_ignored_only_on_windows() {
        assert_eq!(root("/TR").contains(&folder("/tr/trunk")), cfg!(windows));
    }

    #[test]
    fn a_relative_root_resolves_against_the_current_folder() {
        let current = std::env::current_dir().unwrap();
        let root = WorkspaceRoot::parse(Path::new("workspace")).unwrap();

        assert!(root.contains(&current.join("workspace").join("src").to_string_lossy()));
        assert!(!root.contains(&current.to_string_lossy()));
        assert_eq!(
            root.to_string(),
            current.join("workspace").display().to_string()
        );
    }
}
