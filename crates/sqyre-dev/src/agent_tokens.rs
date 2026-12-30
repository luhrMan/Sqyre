//! `make agent-tokens`: the tokens each agent in `.claude/agents/` has used on
//! this checkout and its worktrees, from the logs Claude Code keeps of every run.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::files::{name, read, FileContext, FileError};

const AGENTS: &str = ".claude/agents";

#[derive(Debug, thiserror::Error)]
pub(crate) enum TokensError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error("{} is not a log this can read", path.display())]
    Log {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{} has no Claude Code logs of {}", projects.display(), checkout.display())]
    NoLogs {
        projects: PathBuf,
        checkout: PathBuf,
    },
}

/// `agent-<id>.meta.json`, beside the run's log.
#[derive(Debug, Deserialize)]
struct Meta {
    #[serde(rename = "agentType")]
    agent: String,
}

/// One line of a run's log. Only the model's answers have usage.
#[derive(Debug, Deserialize)]
struct Entry {
    message: Option<Message>,
}

#[derive(Debug, Deserialize)]
struct Message {
    id: Option<String>,
    usage: Option<Usage>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Usage {
    #[serde(rename = "input_tokens")]
    input: u64,
    #[serde(rename = "cache_creation_input_tokens")]
    cache_write: u64,
    #[serde(rename = "cache_read_input_tokens")]
    cache_read: u64,
    #[serde(rename = "output_tokens")]
    output: u64,
}

impl Tally {
    fn add(&mut self, other: Self) {
        self.runs += other.runs;
        self.usage.add(other.usage);
    }
}

impl Usage {
    fn add(&mut self, other: Self) {
        self.input += other.input;
        self.cache_write += other.cache_write;
        self.cache_read += other.cache_read;
        self.output += other.output;
    }

    fn total(self) -> u64 {
        self.input + self.cache_write + self.cache_read + self.output
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    runs: u64,
    usage: Usage,
}

/// Prints what each agent of the checkout at `root` used, from the logs in
/// `projects`. Claude Code files them under `checkout`, the host's path to it.
pub(crate) fn run(root: &Path, projects: &Path, checkout: &Path) -> Result<bool, TokensError> {
    let mut tallies: BTreeMap<String, Tally> = agents(&root.join(AGENTS))?
        .into_iter()
        .map(|agent| (agent, Tally::default()))
        .collect();
    let project = project_name(checkout);
    let mut dirs = list(projects)?;
    dirs.retain(|dir| is_project(name(dir), &project));
    if dirs.is_empty() {
        return Err(TokensError::NoLogs {
            projects: projects.to_path_buf(),
            checkout: checkout.to_path_buf(),
        });
    }
    for dir in dirs {
        for session in list(&dir)?.iter().filter(|path| path.is_dir()) {
            count_session(session, &mut tallies)?;
        }
    }
    print!("{}", table(&tallies));
    Ok(true)
}

/// The agents defined in `dir`, one per Markdown file.
fn agents(dir: &Path) -> Result<Vec<String>, TokensError> {
    let files = list(dir)?;
    let names = files
        .iter()
        .filter_map(|path| name(path).strip_suffix(".md"));
    Ok(names.map(str::to_owned).collect())
}

/// The directory name Claude Code gives the project at `path`.
fn project_name(path: &Path) -> String {
    // Rebuilt from its parts, a path has no slash at its end.
    let path: PathBuf = path.components().collect();
    path.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Whether `dir` holds the logs of `project` or of one of its worktrees: the agent
/// ones in `worktrees/`, or those Claude Code makes in `.claude/worktrees/`.
fn is_project(dir: &str, project: &str) -> bool {
    dir.strip_prefix(project).is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with("-worktrees-")
            || rest.starts_with("--claude-worktrees-")
    })
}

/// Adds the runs a session started. Agents without a tally are not counted.
fn count_session(session: &Path, tallies: &mut BTreeMap<String, Tally>) -> Result<(), TokensError> {
    let dir = session.join("subagents");
    if !dir.is_dir() {
        return Ok(());
    }
    for path in list(&dir)? {
        let Some(run) = name(&path).strip_suffix(".meta.json") else {
            continue;
        };
        let meta: Meta = parse(&path, &read(&path)?)?;
        if let Some(tally) = tallies.get_mut(&meta.agent) {
            let log = dir.join(format!("{run}.jsonl"));
            let usage = usage(&log, &read(&log)?)?;
            tally.add(Tally { runs: 1, usage });
        }
    }
    Ok(())
}

/// What a run's log adds up to. An answer has a line for each of its parts, and
/// every line repeats the usage of the whole answer.
fn usage(path: &Path, log: &str) -> Result<Usage, TokensError> {
    let mut answers = HashMap::new();
    // A line without its end is still being written.
    for line in log
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
    {
        let entry: Entry = parse(path, line)?;
        if let Some(Message {
            id: Some(id),
            usage: Some(usage),
        }) = entry.message
        {
            answers.insert(id, usage);
        }
    }
    let mut sum = Usage::default();
    for usage in answers.into_values() {
        sum.add(usage);
    }
    Ok(sum)
}

fn table(tallies: &BTreeMap<String, Tally>) -> String {
    let mut all = Tally::default();
    for tally in tallies.values() {
        all.add(*tally);
    }
    let width = tallies.keys().map(String::len).max().unwrap_or(0).max(5);
    let mut table = format!(
        "{:width$} {:>6} {:>12} {:>12} {:>14} {:>12} {:>14} {:>12}\n",
        "agent", "runs", "input", "cache write", "cache read", "output", "total", "per run"
    );
    let rows = tallies.iter().map(|(agent, tally)| (agent.as_str(), tally));
    for (agent, Tally { runs, usage }) in rows.chain([("all", &all)]) {
        table += &format!(
            "{agent:width$} {runs:>6} {:>12} {:>12} {:>14} {:>12} {:>14} {:>12}\n",
            grouped(usage.input),
            grouped(usage.cache_write),
            grouped(usage.cache_read),
            grouped(usage.output),
            grouped(usage.total()),
            grouped(usage.total().checked_div(*runs).unwrap_or(0)),
        );
    }
    table
}

/// `n` with a comma between thousands.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn list(dir: &Path) -> Result<Vec<PathBuf>, FileError> {
    std::fs::read_dir(dir)
        .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
        .during("read", dir)
}

fn parse<'a, T: Deserialize<'a>>(path: &Path, text: &'a str) -> Result<T, TokensError> {
    serde_json::from_str(text).map_err(|source| TokensError::Log {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"{"type":"user","message":{"role":"user","content":"go"}}
{"type":"assistant","message":{"id":"a","usage":{"input_tokens":2,"cache_creation_input_tokens":100,"cache_read_input_tokens":0,"output_tokens":30}}}
{"type":"assistant","message":{"id":"a","usage":{"input_tokens":2,"cache_creation_input_tokens":100,"cache_read_input_tokens":0,"output_tokens":30}}}
{"type":"attachment"}
{"type":"assistant","message":{"id":"b","usage":{"input_tokens":1,"cache_read_input_tokens":1000,"output_tokens":5}}}
{"type":"assistant","mess"#;

    const USED: Usage = Usage {
        input: 3,
        cache_write: 100,
        cache_read: 1000,
        output: 35,
    };

    #[test]
    fn an_answer_counts_once_and_an_unfinished_line_not_at_all() {
        assert_eq!(usage(Path::new("log"), LOG).expect("a log"), USED);
    }

    #[test]
    fn a_damaged_line_is_an_error() {
        assert!(usage(Path::new("log"), "{\"mess\n").is_err());
    }

    #[test]
    fn a_checkout_has_its_own_logs_and_its_worktrees() {
        let project = project_name(Path::new("/home/me/My.Sqyre/"));
        assert_eq!(project, "-home-me-My-Sqyre");
        assert!(is_project("-home-me-My-Sqyre", &project));
        assert!(is_project(
            "-home-me-My-Sqyre--claude-worktrees-x",
            &project
        ));
        assert!(is_project("-home-me-My-Sqyre-worktrees-agent-1", &project));
        assert!(!is_project("-home-me-My-Sqyre-docs", &project));
        assert!(!is_project("-home-me", &project));
    }

    #[test]
    fn only_runs_of_known_agents_are_counted() {
        let session = tempfile::tempdir().expect("a directory");
        let dir = session.path().join("subagents");
        std::fs::create_dir(&dir).expect("subagents");
        for (id, agent) in [("1", "vision"), ("2", "vision"), ("3", "Explore")] {
            let meta = format!(r#"{{"agentType":"{agent}"}}"#);
            std::fs::write(dir.join(format!("agent-{id}.meta.json")), meta).expect("meta");
            std::fs::write(dir.join(format!("agent-{id}.jsonl")), LOG).expect("log");
        }
        let mut tallies = BTreeMap::from([("vision".to_owned(), Tally::default())]);
        count_session(session.path(), &mut tallies).expect("a session");
        let mut usage = USED;
        usage.add(USED);
        let expected = Tally { runs: 2, usage };
        assert_eq!(tallies, BTreeMap::from([("vision".to_owned(), expected)]));
    }

    #[test]
    fn thousands_are_grouped() {
        for (n, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(grouped(n), text);
        }
    }
}
