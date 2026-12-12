use regex::Regex;
use serde::Serialize;
use std::{collections::BTreeMap, sync::OnceLock};

const MAX_DETAILS: usize = 12;
const MAX_DETAIL_BYTES: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Runner {
    Rust,
    NodeSpec,
    NodeTap,
    Pytest,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Passed,
    Failed,
    Skipped,
    Errors,
    Cancelled,
    Todo,
    ExpectedFailures,
    UnexpectedPasses,
    Measured,
    Filtered,
    Warnings,
}

type Counts = BTreeMap<Outcome, u64>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    reports: u64,
    counts: Counts,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TestOutput {
    summaries: BTreeMap<Runner, Summary>,
    details: Vec<String>,
    details_limited: bool,
}

#[derive(Default)]
pub(super) struct TestOutputReader {
    output: TestOutput,
    node: Option<(Runner, Vec<u32>)>,
}

impl TestOutputReader {
    pub(super) fn line(&mut self, line: &str) {
        let line = line.trim_end();
        if self.node_line(line) {
            return;
        }
        if let Some(counts) = rust_summary(line) {
            self.report(Runner::Rust, counts);
        } else if let Some(counts) = pytest_summary(line) {
            self.report(Runner::Pytest, counts);
        } else if details_line(line) {
            let detail = line.trim_start();
            if self
                .output
                .details
                .iter()
                .any(|existing| existing == detail)
            {
                return;
            }
            if detail.len() > MAX_DETAIL_BYTES || self.output.details.len() == MAX_DETAILS {
                self.output.details_limited = true;
            } else {
                self.output.details.push(detail.to_owned());
            }
        }
    }

    pub(super) fn gap(&mut self) {
        self.node = None;
    }

    pub(super) fn finish(self) -> Option<TestOutput> {
        (!self.output.summaries.is_empty()).then_some(self.output)
    }

    fn report(&mut self, runner: Runner, counts: impl IntoIterator<Item = (Outcome, u64)>) {
        let summary = self.output.summaries.entry(runner).or_default();
        summary.reports += 1;
        for (outcome, count) in counts {
            *summary.counts.entry(outcome).or_default() += count;
        }
    }

    fn node_line(&mut self, line: &str) -> bool {
        const KEYS: [&str; 7] = [
            "tests",
            "suites",
            "pass",
            "fail",
            "cancelled",
            "skipped",
            "todo",
        ];
        let entry = line
            .strip_prefix("ℹ ")
            .map(|rest| (Runner::NodeSpec, rest))
            .or_else(|| line.strip_prefix("# ").map(|rest| (Runner::NodeTap, rest)))
            .and_then(|(runner, rest)| {
                let (key, value) = rest.split_once(' ')?;
                Some((runner, key, counter(value)?))
            });
        if let Some((runner, "tests", count)) = entry {
            self.node = Some((runner, vec![count]));
            return true;
        }
        if let (Some((runner, key, count)), Some((active, values))) = (entry, &mut self.node) {
            if runner == *active && key == KEYS[values.len()] {
                values.push(count);
                if values.len() == KEYS.len() {
                    let (_, values) = self.node.take().expect("completed Node summary");
                    if values[2..].iter().copied().map(u64::from).sum::<u64>()
                        == u64::from(values[0])
                    {
                        self.report(
                            runner,
                            [
                                (Outcome::Passed, u64::from(values[2])),
                                (Outcome::Failed, u64::from(values[3])),
                                (Outcome::Cancelled, u64::from(values[4])),
                                (Outcome::Skipped, u64::from(values[5])),
                                (Outcome::Todo, u64::from(values[6])),
                            ],
                        );
                    }
                }
                return true;
            }
        }
        self.gap();
        false
    }
}

fn counter(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn rust_summary(line: &str) -> Option<[(Outcome, u64); 5]> {
    let tail = line.strip_prefix("test result: ")?;
    let (result, counts) = tail.split_once(". ")?;
    if !matches!(result, "ok" | "FAILED") {
        return None;
    }
    let mut fields = counts.split("; ");
    let parse = |field: &str, suffix: &str| Some(u64::from(counter(field.strip_suffix(suffix)?)?));
    let passed = parse(fields.next()?, " passed")?;
    let failed = parse(fields.next()?, " failed")?;
    let skipped = parse(fields.next()?, " ignored")?;
    let measured = parse(fields.next()?, " measured")?;
    let filtered = parse(fields.next()?, " filtered out")?;
    if (result == "ok" && failed > 0)
        || fields
            .next()
            .is_some_and(|tail| !tail.starts_with("finished in "))
    {
        return None;
    }
    Some([
        (Outcome::Passed, passed),
        (Outcome::Failed, failed),
        (Outcome::Skipped, skipped),
        (Outcome::Measured, measured),
        (Outcome::Filtered, filtered),
    ])
}

fn pytest_summary(line: &str) -> Option<Counts> {
    let line = if line.starts_with("===") && line.ends_with("===") {
        line.trim_matches('=').trim()
    } else {
        line
    };
    let (results, duration) = line.rsplit_once(" in ")?;
    let (seconds, fraction) = duration.strip_suffix('s')?.split_once('.')?;
    counter(seconds)?;
    counter(fraction)?;
    let mut counts = Counts::new();
    if results == "no tests ran" {
        counts.insert(Outcome::Passed, 0);
        return Some(counts);
    }
    for field in results.split(", ") {
        let (count, label) = field.split_once(' ')?;
        let outcome = match label {
            "passed" => Outcome::Passed,
            "failed" => Outcome::Failed,
            "skipped" => Outcome::Skipped,
            "deselected" => Outcome::Filtered,
            "error" | "errors" => Outcome::Errors,
            "xfailed" => Outcome::ExpectedFailures,
            "xpassed" => Outcome::UnexpectedPasses,
            "warning" | "warnings" => Outcome::Warnings,
            _ => return None,
        };
        if counts.insert(outcome, u64::from(counter(count)?)).is_some() {
            return None;
        }
    }
    Some(counts)
}

fn details_line(line: &str) -> bool {
    static DETAILS: OnceLock<Regex> = OnceLock::new();
    DETAILS
        .get_or_init(|| {
            Regex::new(
                r"(?x)
        ^ (?: test\ .+\ \.\.\.\ FAILED
            | ----\ .+\ stdout\ ----
            | thread\ .+\ panicked\ at\ .+
            | \s* \d+:\s+at\ .+:\d+(?::\d+)?
            | (?:FAILED|ERROR)\ (?:.+\.py(?:::\S+)?|::\S+)(?:\ |$).*
            | .+\.py:\d+:\s+\S.*
            | test\ at\ .+:\d+(?::\d+)?
            | \s*at\ .+:\d+:\d+\)?
            | (?:not\ ok\ \d+\ -\ |\s*✖\ ) .+
            ) $",
            )
            .expect("static test detail pattern")
        })
        .is_match(line)
        && !line.contains(" # TODO")
        && !line.contains(" # SKIP")
        && line != "✖ failing tests:"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_keep_runner_counts_and_failure_locations() {
        let mut reader = TestOutputReader::default();
        for line in [
            "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 2 filtered out; finished in 0.01s",
            "test parser::tests::invalid ... FAILED",
            "thread 'parser::tests::invalid' panicked at src/parser.rs:42:5:",
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s",
            "FAILED tests/test_parser.py::test_bad - ValueError: invalid",
            "tests/test_parser.py:5: ValueError",
            "FAILED ::test_named_path - assertion failed",
            "=== 1 failed, 2 passed, 1 error, 1 xfailed, 2 xpassed, 3 warnings in 0.25s ===",
        ] {
            reader.line(line);
        }
        let output = reader.finish().unwrap();
        let rust = &output.summaries[&Runner::Rust];
        assert_eq!(rust.reports, 2);
        assert_eq!(rust.counts[&Outcome::Passed], 3);
        assert_eq!(rust.counts[&Outcome::Failed], 1);
        assert_eq!(rust.counts[&Outcome::Skipped], 1);
        assert_eq!(rust.counts[&Outcome::Filtered], 2);
        let python = &output.summaries[&Runner::Pytest].counts;
        assert_eq!(python[&Outcome::Errors], 1);
        assert_eq!(python[&Outcome::ExpectedFailures], 1);
        assert_eq!(python[&Outcome::UnexpectedPasses], 2);
        assert_eq!(python[&Outcome::Warnings], 3);
        assert_eq!(output.details.len(), 5);
        assert!(output.details[1].ends_with("src/parser.rs:42:5:"));
    }

    #[test]
    fn node_requires_one_contiguous_report_with_consistent_counts() {
        let mut reader = TestOutputReader::default();
        for (marker, total) in [("#", 7), ("ℹ", 5)] {
            for counts in [
                format!("tests {total}"),
                "suites 2".into(),
                "pass 2".into(),
                "fail 1".into(),
                "cancelled 1".into(),
                "skipped 0".into(),
                "todo 1".into(),
            ] {
                reader.line(&format!("{marker} {counts}"));
            }
        }
        reader.line("# tests 1");
        reader.gap();
        for line in [
            "# suites 0",
            "# pass 1",
            "# fail 0",
            "# cancelled 0",
            "# skipped 0",
            "# todo 0",
        ] {
            reader.line(line);
        }
        let output = reader.finish().unwrap();
        assert_eq!(output.summaries.len(), 1);
        let spec = &output.summaries[&Runner::NodeSpec];
        assert_eq!(spec.counts[&Outcome::Passed], 2);
        assert_eq!(spec.counts[&Outcome::Cancelled], 1);
        assert_eq!(spec.counts[&Outcome::Todo], 1);
    }
}
