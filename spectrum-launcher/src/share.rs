//! Sends programs by committing their listings to this repository.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use anyhow::{Context, Result, bail};

const FOLDER: &str = "programs";

#[derive(Debug, PartialEq)]
pub enum Sent {
    Now,
    /// Committed here, but not pushed: goes out with the next successful push.
    Later,
}

pub struct Repo {
    dir: PathBuf,
    /// Git allows only one operation at a time.
    busy: Mutex<()>,
}

impl Repo {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, busy: Mutex::new(()) }
    }

    /// Commits the listing as programs/NAME.bas and pushes it.
    pub fn send(&self, name: &str, listing: &str) -> Result<Sent> {
        let _busy = self.busy.lock().unwrap();
        let file = format!("{FOLDER}/{}.bas", file_stem(name));
        let path = self.dir.join(&file);
        if !self.dir.join(".git").exists() {
            bail!("{} is not a git clone", self.dir.display());
        }
        std::fs::create_dir_all(self.dir.join(FOLDER))?;
        std::fs::write(&path, listing)
            .with_context(|| format!("cannot write {}", path.display()))?;

        self.git(&["add", "--", &file])?;
        if self.git(&["diff", "--cached", "--quiet", "--", &file]).is_err() {
            let message = format!("Add program {name} from the Spectrum");
            self.git(&["commit", "--quiet", "-m", &message, "--", &file])?;
        }
        Ok(match self.pull_and_push() {
            Ok(()) => Sent::Now,
            Err(_) => Sent::Later,
        })
    }

    /// Pushes everything committed so far, on top of what others pushed.
    pub fn push(&self) -> Result<()> {
        let _busy = self.busy.lock().unwrap();
        self.pull_and_push()
    }

    fn pull_and_push(&self) -> Result<()> {
        // While rebasing, "theirs" is the Spectrum's own version.
        let pull = ["pull", "--quiet", "--rebase", "--autostash", "-X", "theirs"];
        if let Err(error) = self.git(&pull) {
            let _ = self.git(&["rebase", "--abort"]);
            return Err(error);
        }
        self.git(&["push", "--quiet", "origin", "HEAD"])
    }

    fn git(&self, args: &[&str]) -> Result<()> {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(["-c", "user.name=ZX Spectrum", "-c", "user.email=spectrum@localhost"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            // Never wait for a password or a dead network.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=5",
            )
            .stdin(Stdio::null())
            .output()
            .context("cannot run git")?;
        if !output.status.success() {
            bail!("git {}: {}", args[0], String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(())
    }
}

/// The name of a tape or listing: its file name without the extension.
pub fn program_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Makes a program name safe to use as a file name on any system.
fn file_stem(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '-' })
        .collect();
    match safe.trim_matches(['-', '.']) {
        "" => "untitled".into(),
        stem => stem.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(dir: &Path, script: &str) -> String {
        let out = Command::new("sh").current_dir(dir).args(["-ec", script]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    #[test]
    fn names_become_safe_files() {
        assert_eq!(file_stem("ratespiel"), "ratespiel");
        assert_eq!(file_stem("mein spiel?"), "mein-spiel");
        assert_eq!(file_stem("../x"), "x");
        assert_eq!(file_stem("??"), "untitled");
    }

    #[test]
    fn sends_queues_and_merges() {
        let root = std::env::temp_dir().join(format!("spectrum-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        sh(
            &root,
            "git init -q --bare -b main hub.git
             git clone -q hub.git papa 2>/dev/null; cd papa
             git config user.name P; git config user.email p@localhost
             git config commit.gpgsign false
             git checkout -q -B main; echo hi > README; git add .; git commit -qm init
             git push -q origin main; cd ..; git clone -q hub.git pi",
        );
        let repo = Repo::new(root.join("pi"));
        let show = |file: &str| sh(&root, &format!("git -C hub.git show main:programs/{file}"));

        assert_eq!(repo.send("spiel", "10 CLS\n").unwrap(), Sent::Now);
        assert_eq!(show("spiel.bas"), "10 CLS\n");
        // Sending the same program again is fine.
        assert_eq!(repo.send("spiel", "10 CLS\n").unwrap(), Sent::Now);

        // Papa edits the same line; the Spectrum's newer version wins.
        sh(&root, "cd papa; git pull -q; echo '10 NEW' > programs/spiel.bas; git commit -qam p; git push -q");
        assert_eq!(repo.send("spiel", "10 STOP\n").unwrap(), Sent::Now);
        assert_eq!(show("spiel.bas"), "10 STOP\n");

        // Offline: kept, then delivered with the next one.
        sh(&root, "mv hub.git away.git");
        assert_eq!(repo.send("eins", "10 CLS\n").unwrap(), Sent::Later);
        sh(&root, "mv away.git hub.git");
        assert_eq!(repo.send("zwei", "10 CLS\n").unwrap(), Sent::Now);
        assert_eq!(show("eins.bas"), "10 CLS\n");
        assert_eq!(show("zwei.bas"), "10 CLS\n");

        std::fs::remove_dir_all(&root).unwrap();
    }
}
