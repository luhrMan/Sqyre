//! Reads the line records of an lcov report.

use std::collections::BTreeMap;

/// One source file of a report: how often each instrumented line ran.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FileLines {
    /// The path as reported, with `/` separators.
    pub(crate) path: String,
    pub(crate) hits: BTreeMap<usize, u64>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("line {line} of the coverage report is not a valid record")]
pub(crate) struct BadRecord {
    line: usize,
}

pub(crate) fn parse(report: &str) -> Result<Vec<FileLines>, BadRecord> {
    let mut files: Vec<FileLines> = Vec::new();
    for (i, record) in report.lines().enumerate() {
        let bad = BadRecord { line: i + 1 };
        if let Some(path) = record.strip_prefix("SF:") {
            files.push(FileLines {
                path: path.trim().replace('\\', "/"),
                hits: BTreeMap::new(),
            });
        } else if let Some(data) = record.strip_prefix("DA:") {
            // `DA:<line>,<hits>`, with an optional checksum after a second comma.
            let mut parts = data.trim().split(',');
            let line = parts.next().and_then(|part| part.parse().ok());
            let hits = parts.next().and_then(|part| part.parse().ok());
            let (Some(file), Some(line), Some(hits)) = (files.last_mut(), line, hits) else {
                return Err(bad);
            };
            file.hits.insert(line, hits);
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_keeps_its_own_lines() {
        let files = parse("SF:/w/a.rs\nFN:1,x\nDA:1,4\nDA:2,0,sum\nend_of_record\nSF:/w/b.rs\nDA:9,1\nend_of_record\n")
            .expect("valid report");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "/w/a.rs");
        assert_eq!(files[0].hits, BTreeMap::from([(1, 4), (2, 0)]));
        assert_eq!(files[1].hits, BTreeMap::from([(9, 1)]));
    }

    #[test]
    fn a_broken_line_record_is_an_error() {
        assert_eq!(parse("SF:/w/a.rs\nDA:1\n"), Err(BadRecord { line: 2 }));
        assert_eq!(parse("DA:1,1\n"), Err(BadRecord { line: 1 }));
    }
}
