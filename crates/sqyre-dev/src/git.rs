//! Runs git on one checkout.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

#[derive(Debug, thiserror::Error)]
pub(crate) enum GitError {
    #[error("cannot start git")]
    Start(#[source] io::Error),
    #[error("git {} failed ({status})", args.join(" "))]
    Failed {
        args: Vec<String>,
        status: ExitStatus,
    },
}

#[derive(Debug)]
pub(crate) struct Git {
    dir: PathBuf,
}

impl Git {
    /// The repository `dir` is in, whatever `GIT_DIR` says: a hook sets it, and
    /// a test's commits must never land in the real repository.
    pub(crate) fn at(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command.current_dir(&self.dir).args(args);
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(name);
        }
        command
    }

    /// What the command prints.
    pub(crate) fn bytes(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let output = self
            .command(args)
            .stderr(Stdio::inherit())
            .output()
            .map_err(GitError::Start)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(GitError::Failed {
                args: args.iter().map(ToString::to_string).collect(),
                status: output.status,
            })
        }
    }

    /// What the command prints, without the newlines at its end.
    pub(crate) fn text(&self, args: &[&str]) -> Result<String, GitError> {
        let bytes = self.bytes(args)?;
        Ok(String::from_utf8_lossy(&bytes)
            .trim_end_matches('\n')
            .to_owned())
    }

    /// The NUL-separated entries a `-z` command prints.
    pub(crate) fn entries(&self, args: &[&str]) -> Result<Vec<String>, GitError> {
        let bytes = self.bytes(args)?;
        Ok(bytes
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .map(|entry| String::from_utf8_lossy(entry).into_owned())
            .collect())
    }

    /// What the command prints, or `None` when git answers no.
    fn answer(&self, args: &[&str]) -> Result<Option<Vec<u8>>, GitError> {
        let output = self.command(args).output().map_err(GitError::Start)?;
        Ok(output.status.success().then_some(output.stdout))
    }

    /// The full id of the commit `rev` names, if there is one.
    pub(crate) fn commit(&self, rev: &str) -> Result<Option<String>, GitError> {
        let rev = format!("{rev}^{{commit}}");
        let id = self.answer(&["rev-parse", "--verify", "--quiet", &rev])?;
        Ok(id.map(|id| String::from_utf8_lossy(&id).trim().to_owned()))
    }

    pub(crate) fn merge_base(&self, a: &str, b: &str) -> Result<String, GitError> {
        self.text(&["merge-base", a, b])
    }

    /// Where the checked-out branch left `main`, if there is a `main`.
    pub(crate) fn main_base(&self) -> Result<Option<String>, GitError> {
        for main in ["origin/main", "main"] {
            if self.commit(main)?.is_some() {
                if let Some(base) = self.answer(&["merge-base", "HEAD", main])? {
                    return Ok(Some(String::from_utf8_lossy(&base).trim().to_owned()));
                }
            }
        }
        Ok(None)
    }

    /// The repository's own directory, one for all its worktrees.
    pub(crate) fn shared_dir(&self) -> Result<PathBuf, GitError> {
        self.text(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .map(PathBuf::from)
    }

    /// The content of `path` in commit `rev`, if it is there.
    pub(crate) fn blob(&self, rev: &str, path: &str) -> Result<Option<Vec<u8>>, GitError> {
        self.answer(&["cat-file", "blob", &format!("{rev}:{path}")])
    }
}

/// A throwaway repository for tests.
#[cfg(test)]
pub(crate) struct TestRepo {
    dir: tempfile::TempDir,
    pub(crate) git: Git,
}

#[cfg(test)]
impl TestRepo {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let git = Git::at(dir.path());
        for args in [
            ["init", "-q", "-b", "main"].as_slice(),
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
            &["config", "core.autocrlf", "false"],
        ] {
            git.bytes(args).expect("git sets the repository up");
        }
        Self { dir, git }
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let path = self.dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("file has a directory")).expect("directory");
        std::fs::write(path, text).expect("file");
    }

    /// Commits everything and returns the commit's id.
    pub(crate) fn commit(&self, subject: &str) -> String {
        self.git.bytes(&["add", "-A"]).expect("git add");
        self.git
            .bytes(&["commit", "-q", "-m", subject])
            .expect("git commit");
        self.git.text(&["rev-parse", "HEAD"]).expect("commit id")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_commit_or_file_is_none() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one\n");
        let commit = repo.commit("one");
        assert_eq!(repo.git.commit("HEAD").expect("git runs"), Some(commit));
        assert_eq!(repo.git.commit("gone").expect("git runs"), None);
        assert_eq!(
            repo.git.blob("HEAD", "a.txt").expect("git runs"),
            Some(b"one\n".to_vec())
        );
        assert_eq!(repo.git.blob("HEAD", "b.txt").expect("git runs"), None);
    }

    #[test]
    fn worktrees_share_one_directory() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one\n");
        repo.commit("one");
        repo.git
            .bytes(&["worktree", "add", "-q", "tree"])
            .expect("git worktree");
        let tree = Git::at(&repo.git.dir().join("tree"));
        assert_eq!(
            tree.shared_dir().expect("git runs"),
            repo.git.shared_dir().expect("git runs")
        );
    }

    #[test]
    fn a_branch_starts_where_it_left_main() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one\n");
        let root = repo.commit("one");
        repo.git
            .bytes(&["checkout", "-q", "-b", "work"])
            .expect("git checkout");
        repo.write("a.txt", "two\n");
        repo.commit("two");
        assert_eq!(repo.git.main_base().expect("git runs"), Some(root));
    }
}
