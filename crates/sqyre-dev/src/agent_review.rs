//! `make agent-review`: a local, read-only review of the commits since main by
//! the Cursor `agent` CLI. A Block finding fails it.

use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

use serde::Deserialize;

use crate::diff_quality::{self, DiffError, Range};
use crate::git::{Git, GitError};

const PROMPT: &str = include_str!("agent_review_prompt.md");
const PACKET: &str = "target/agent-review-packet.md";
const VERDICT: &str = "target/agent-review-verdict.md";

/// Most characters of diff in a packet: all commits together, and the
/// uncommitted changes.
const COMMITS_BUDGET: usize = 100_000;
const WORKTREE_BUDGET: usize = 20_000;
/// The largest untracked file a packet holds, in bytes.
const UNTRACKED_LIMIT: usize = 32_768;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ReviewError {
    #[error(transparent)]
    Diff(#[from] DiffError),
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("no main branch to compare with")]
    NoMain,
    #[error("cannot use {path}")]
    File {
        path: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("cannot start the Cursor agent CLI; is it installed?")]
    Start(#[source] io::Error),
    #[error("the agent CLI failed ({0})")]
    Agent(ExitStatus),
    #[error("the agent's answer is not valid")]
    Answer(#[from] serde_json::Error),
    #[error("the agent's answer has no result")]
    NoResult,
    #[error("the reviewer changed the worktree")]
    WorktreeChanged,
    #[error("the verdict has no AGENT_REVIEW_BLOCK line, so the review did not finish")]
    Unfinished,
}

/// The part of the agent CLI's JSON answer that is read.
#[derive(Debug, Deserialize)]
struct Answer {
    result: Option<String>,
}

/// Reviews from `base`, or where the branch left main, to `head`, or `HEAD`.
/// False on a Block finding.
pub(crate) fn run(git: &Git, base: Option<&str>, head: Option<&str>) -> Result<bool, ReviewError> {
    let head = head.unwrap_or("HEAD");
    let base = match base.filter(|base| !base.is_empty()) {
        Some(base) => base.to_owned(),
        None => git.main_base()?.ok_or(ReviewError::NoMain)?,
    };
    let base = git.merge_base(
        &diff_quality::commit(git, &base)?,
        &diff_quality::commit(git, head)?,
    )?;
    let before = status(git)?;
    if commits(git, &base, head)?.is_empty() && before.is_empty() {
        println!("agent-review: nothing to review");
        return Ok(true);
    }

    let root = git.dir();
    write(root, PACKET, &packet(git, &base, head)?)?;
    let verdict = ask_agent(root)?;
    write(root, VERDICT, &verdict)?;
    println!("{}", verdict.trim_end());
    if status(git)? != before {
        return Err(ReviewError::WorktreeChanged);
    }
    let passed = passes(&verdict)?;
    println!("agent-review: {}", if passed { "pass" } else { "block" });
    Ok(passed)
}

fn write(root: &Path, path: &'static str, text: &str) -> Result<(), ReviewError> {
    let file = root.join(path);
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, text))
        .map_err(|source| ReviewError::File { path, source })
}

/// The agent's verdict on the packet.
fn ask_agent(root: &Path) -> Result<String, ReviewError> {
    // The agent's sandbox can write under `target/`, not in the system's temp
    // directory.
    const TMP: &str = "target/tmp";
    let tmp = root.join(TMP);
    std::fs::create_dir_all(&tmp).map_err(|source| ReviewError::File { path: TMP, source })?;
    let output = Command::new("agent")
        .current_dir(root)
        .env("TMPDIR", &tmp)
        .args(["--mode", "ask", "--print", "--output-format", "json"])
        .args(["--trust", "--sandbox", "enabled", "--workspace"])
        .arg(root)
        .arg(format!(
            "{}\n\nRead {PACKET} and reply with the verdict only.",
            PROMPT.trim_end()
        ))
        .stderr(Stdio::inherit())
        .output()
        .map_err(ReviewError::Start)?;
    if !output.status.success() {
        return Err(ReviewError::Agent(output.status));
    }
    let answer: Answer = serde_json::from_slice(&output.stdout)?;
    let mut verdict = answer
        .result
        .filter(|result| !result.trim().is_empty())
        .ok_or(ReviewError::NoResult)?;
    if !verdict.ends_with('\n') {
        verdict.push('\n');
    }
    Ok(verdict)
}

/// Whether a verdict has no Block finding. Block wins when the flag and the
/// bullets disagree.
fn passes(verdict: &str) -> Result<bool, ReviewError> {
    let mut flag = None;
    let mut in_block = false;
    let mut blocked = false;
    for line in verdict.lines().map(str::trim_end) {
        match line.strip_prefix("AGENT_REVIEW_BLOCK=") {
            Some("0") => flag = Some(false),
            Some("1") => flag = Some(true),
            Some(_) | None => {}
        }
        if line == "Block:" {
            in_block = true;
        } else if line == "Should:"
            || line == "Note:"
            || line.starts_with("Commit quality ")
            || line.starts_with("AGENT_REVIEW_BLOCK=")
        {
            in_block = false;
        } else if in_block {
            // The prompt forbids placeholder bullets; some come anyway.
            blocked |= line
                .trim_start()
                .strip_prefix('-')
                .filter(|bullet| bullet.starts_with(char::is_whitespace))
                .is_some_and(|bullet| !["none", "n/a", "—", "-"].contains(&bullet.trim()));
        }
    }
    let flag = flag.ok_or(ReviewError::Unfinished)?;
    Ok(!flag && !blocked)
}

fn status(git: &Git) -> Result<String, GitError> {
    git.text(&["status", "--porcelain", "--untracked-files=normal"])
}

/// The commits after `base`, oldest first.
fn commits(git: &Git, base: &str, head: &str) -> Result<Vec<String>, GitError> {
    let range = format!("{base}..{head}");
    let list = git.text(&["rev-list", "--reverse", "--first-parent", &range])?;
    Ok(list.lines().map(str::to_owned).collect())
}

/// What the agent reads: the diff-quality findings, each commit with the
/// rubrics that apply to it, and the uncommitted changes.
fn packet(git: &Git, base: &str, head: &str) -> Result<String, ReviewError> {
    let range = Range::resolve(git, Some(base), Some(head))?;
    let findings = diff_quality::check(git, &range)?;
    let mut out =
        format!("# Review packet\n\nBase: {base}\nHead: {head}\n\n## Aggregate diff-quality\n\n");
    if findings.is_empty() {
        out.push_str("pass\n");
    }
    for finding in findings {
        push(&mut out, format_args!("diff-quality: {finding}\n"));
    }
    out.push('\n');

    let commits = commits(git, base, head)?;
    if commits.is_empty() {
        out.push_str("No commits in range.\n\n");
    }
    let mut room = COMMITS_BUDGET;
    for commit in commits {
        let parent = git.text(&["rev-parse", &format!("{commit}^")])?;
        let subject = git.text(&["log", "-1", "--format=%s", &commit])?;
        let paths = git.entries(&["diff", "-z", "--name-only", &parent, &commit])?;
        push(
            &mut out,
            format_args!("## Commit {commit}\n\n{subject}\n\n### Rubrics\n\n"),
        );
        for rubric in rubrics(&paths) {
            push(&mut out, format_args!("- {rubric}\n"));
        }
        out.push_str("\n### Diff\n\n");
        if room == 0 {
            push(
                &mut out,
                format_args!("(truncated; run `git diff {parent} {commit}`)\n\n"),
            );
            continue;
        }
        let diff = git.text(&["diff", "-U3", &parent, &commit])?;
        push_capped(&mut out, &diff, room);
        room = room.saturating_sub(diff.chars().count());
    }

    out.push_str("## Uncommitted\n\n");
    if status(git)?.is_empty() {
        out.push_str("none\n");
    } else {
        push_capped(&mut out, &uncommitted(git)?, WORKTREE_BUDGET);
    }
    Ok(out)
}

fn push(out: &mut String, text: std::fmt::Arguments<'_>) {
    out.write_fmt(text).expect("a String takes any text");
}

/// Adds `text` as a code block, cut to `limit` characters.
fn push_capped(out: &mut String, text: &str, limit: usize) {
    let (text, cut) = match text.char_indices().nth(limit) {
        Some((end, _)) => (&text[..end], "\n...(truncated)"),
        None => (text, ""),
    };
    push(out, format_args!("```\n{text}{cut}\n```\n\n"));
}

/// The rule files that bind a commit touching `paths`.
fn rubrics(paths: &[String]) -> Vec<&'static str> {
    let touches = |dirs: &[&str]| {
        paths
            .iter()
            .any(|path| dirs.iter().any(|dir| path.starts_with(dir)))
    };
    let mut rubrics = Vec::new();
    if touches(&["crates/"]) {
        rubrics.extend(["AGENTS.md", "crates/AGENTS.md"]);
    }
    if touches(&[
        "crates/sqyre-app/",
        "crates/sqyre-overlay/",
        "crates/sqyre-executor/src/search/",
        "docs/examples/",
    ]) {
        rubrics.push("docs/examples/README.md");
    }
    rubrics
}

fn uncommitted(git: &Git) -> Result<String, ReviewError> {
    let mut out = git.text(&["diff", "-U3", "HEAD"])?;
    for path in git.entries(&["ls-files", "-z", "--others", "--exclude-standard"])? {
        let file = git.dir().join(&path);
        if !file.is_file() {
            continue;
        }
        let bytes = std::fs::read(&file).map_err(|source| DiffError::Read {
            path: path.clone(),
            source,
        })?;
        if bytes.len() > UNTRACKED_LIMIT || bytes.contains(&0) {
            push(&mut out, format_args!("\n--- {path} --- (skipped)"));
        } else {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim_end_matches('\n');
            push(&mut out, format_args!("\n--- {path} ---\n{text}"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TestRepo;

    #[test]
    fn a_verdict_passes_without_block_findings() {
        for verdict in [
            "Commit quality abc: pass\nAGENT_REVIEW_BLOCK=0\n",
            "Commit quality abc: issues found\nShould:\n- a.rs:1 — smell\nAGENT_REVIEW_BLOCK=0\n",
            "Block:\n- none\nNote:\n- a.rs:1 — idea\nAGENT_REVIEW_BLOCK=0  \n",
        ] {
            assert!(passes(verdict).expect("finished review"), "{verdict}");
        }
    }

    #[test]
    fn a_block_bullet_or_flag_fails_the_verdict() {
        for verdict in [
            "Block:\n- a.rs:1 — shim\nAGENT_REVIEW_BLOCK=1\n",
            "Commit quality abc: pass\nAGENT_REVIEW_BLOCK=1\n",
            "Block:\n- a.rs:1 — shim\nAGENT_REVIEW_BLOCK=0\n",
        ] {
            assert!(!passes(verdict).expect("finished review"), "{verdict}");
        }
    }

    #[test]
    fn a_verdict_without_its_flag_is_unfinished() {
        assert!(matches!(
            passes("Commit quality abc: pass\n"),
            Err(ReviewError::Unfinished)
        ));
    }

    #[test]
    fn a_packet_holds_each_commit_and_the_uncommitted_files() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one\n");
        let root = repo.commit("root");
        let empty = packet(&repo.git, &root, "HEAD").expect("packet");
        assert!(empty.contains("No commits in range.\n"));
        assert!(empty.ends_with("## Uncommitted\n\nnone\n"));

        repo.write("crates/sqyre-app/src/lib.rs", "fn ui() {}\n");
        let commit = repo.commit("add ui");
        repo.write("a.txt", "two\n");
        repo.write("new.txt", "fresh\n");
        repo.write("image.bin", "a\0b");
        let packet = packet(&repo.git, &root, "HEAD").expect("packet");
        for part in [
            "diff-quality: UI or search change",
            &format!("## Commit {commit}\n\nadd ui\n"),
            "- AGENTS.md\n- crates/AGENTS.md\n- docs/examples/README.md\n",
            "+fn ui() {}",
            "-one\n+two",
            "--- new.txt ---\nfresh",
            "--- image.bin --- (skipped)",
        ] {
            assert!(packet.contains(part), "{part:?} is not in:\n{packet}");
        }
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let mut out = String::new();
        push_capped(&mut out, "éèê", 2);
        assert_eq!(out, "```\néè\n...(truncated)\n```\n\n");
        out.clear();
        push_capped(&mut out, "éè", 2);
        assert_eq!(out, "```\néè\n```\n\n");
    }
}
