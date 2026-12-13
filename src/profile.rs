use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use clap::Subcommand;

const DEFAULT: &str = "default";

#[derive(Subcommand)]
pub enum ProfileCmd {
    /// Make a profile the active one; `meili login` creates it
    Use {
        #[arg(value_parser = name)]
        name: String,
    },
    /// List the profiles, the active one marked with `*`
    Ls,
}

/// A profile name becomes a directory name, so it stays one plain path component.
pub fn name(s: &str) -> Result<String, String> {
    let plain = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if s.is_empty() || !plain {
        Err("a profile name takes letters, digits, '-' and '_'".to_string())
    } else {
        Ok(s.to_string())
    }
}

pub fn active(root: &Path) -> Result<String> {
    let path = root.join("profile");
    match std::fs::read_to_string(&path) {
        Ok(s) => name(s.trim()).map_err(|e| anyhow::anyhow!("{}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(DEFAULT.to_string()),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

pub fn run(root: &Path, active: &str, cmd: ProfileCmd) -> Result<()> {
    match cmd {
        ProfileCmd::Use { name } => {
            set_active(root, &name)?;
            eprintln!("using profile {name}");
        }
        ProfileCmd::Ls => {
            for p in list(root, active)? {
                let mark = if p == active { '*' } else { ' ' };
                println!("{mark} {p}");
            }
        }
    }
    Ok(())
}

fn set_active(root: &Path, name: &str) -> Result<()> {
    std::fs::create_dir_all(root).context("create config dir")?;
    let path = root.join("profile");
    std::fs::write(&path, format!("{name}\n")).with_context(|| format!("write {}", path.display()))
}

/// The profiles on disk plus the active one, which has no directory until its first login.
fn list(root: &Path, active: &str) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::from([active.to_string()]);
    let dir = root.join("profiles");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(names),
        Err(e) => return Err(e).with_context(|| format!("read {}", dir.display())),
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            names.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Root(PathBuf);

    impl Root {
        fn new(test: &str) -> Root {
            let dir =
                std::env::temp_dir().join(format!("meili-profile-{test}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Root(dir)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn active_is_default_without_a_profile_file() {
        let root = Root::new("default");

        assert_eq!(active(&root.0).unwrap(), "default");
    }

    #[test]
    fn active_is_the_profile_last_used() {
        let root = Root::new("use");
        set_active(&root.0, "work").unwrap();
        set_active(&root.0, "home").unwrap();

        assert_eq!(active(&root.0).unwrap(), "home");
    }

    #[test]
    fn active_rejects_a_bad_name_in_the_profile_file() {
        let root = Root::new("bad");
        std::fs::write(root.0.join("profile"), "../x\n").unwrap();

        assert!(active(&root.0).is_err());
    }

    #[test]
    fn list_is_sorted_and_includes_an_active_profile_without_directory() {
        let root = Root::new("list");
        std::fs::create_dir_all(root.0.join("profiles").join("work")).unwrap();
        std::fs::create_dir_all(root.0.join("profiles").join("default")).unwrap();

        let got = list(&root.0, "home").unwrap();

        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            ["default", "home", "work"]
        );
    }

    #[test]
    fn list_without_profiles_directory_is_the_active_profile() {
        let root = Root::new("empty");

        let got = list(&root.0, "default").unwrap();

        assert_eq!(got.into_iter().collect::<Vec<_>>(), ["default"]);
    }

    #[test]
    fn name_is_one_plain_path_component() {
        assert!(name("work").is_ok());
        assert!(name("work-2_b").is_ok());
        assert!(name("").is_err());
        assert!(name("a/b").is_err());
        assert!(name("..").is_err());
        assert!(name("a b").is_err());
    }
}
