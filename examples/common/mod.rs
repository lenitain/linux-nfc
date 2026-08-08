//! Shared helpers for the verification examples: a PASS/FAIL/SKIP report
//! table and a tiny argument parser.

use std::collections::HashMap;

/// Result status of one verification item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Verified as expected.
    Pass,
    /// Verified but behaved differently than expected (non-zero exit).
    Fail,
    /// Not applicable / could not be exercised in this environment.
    Skip,
    /// Informational observation (never affects the exit code).
    Info,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Skip => "SKIP",
            Self::Info => "INFO",
        }
    }
}

/// One row of the verification report.
pub struct Item {
    pub name: String,
    pub status: Status,
    pub detail: String,
}

/// Collects verification items and prints a PLAN.md-style table.
#[derive(Default)]
pub struct Report {
    pub items: Vec<Item>,
}

impl Report {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Add a row.
    pub fn add(&mut self, name: impl Into<String>, status: Status, detail: impl std::fmt::Display) {
        self.items.push(Item {
            name: name.into(),
            status,
            detail: detail.to_string(),
        });
    }

    /// Print the table; rows are aligned by status label.
    pub fn print(&self) {
        let width = self.items.iter().map(|i| i.name.len()).max().unwrap_or(0);
        let rule = format!("{:=<width$}", "", width = width + 34);
        println!();
        println!("{rule}");
        let header = format!(
            "{:<width$}  {:4}  {}",
            "item",
            "st",
            "detail",
            width = width
        );
        println!("{header}");
        println!("{rule}");
        for it in &self.items {
            println!(
                "{:<width$}  {:4}  {}",
                it.name,
                it.status.label(),
                it.detail,
                width = width
            );
        }
        println!("{rule}");
    }

    /// 0 when no FAIL, otherwise 1.
    pub fn exit_code(&self) -> i32 {
        if self.items.iter().any(|i| i.status == Status::Fail) {
            1
        } else {
            0
        }
    }

    /// Count of each status, for the summary line.
    pub fn summary(&self) -> String {
        let p = self
            .items
            .iter()
            .filter(|i| i.status == Status::Pass)
            .count();
        let f = self
            .items
            .iter()
            .filter(|i| i.status == Status::Fail)
            .count();
        let s = self
            .items
            .iter()
            .filter(|i| i.status == Status::Skip)
            .count();
        let i = self
            .items
            .iter()
            .filter(|i| i.status == Status::Info)
            .count();
        format!("{p} passed, {f} failed, {s} skipped, {i} info")
    }
}

/// Tiny `--key value` / `--flag` parser for example CLI arguments.
pub fn parse_args(usage: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        let key = a.trim_start_matches('-').to_string();
        if let Some(v) = args.peek()
            && !v.starts_with('-')
        {
            map.insert(key.clone(), args.next().unwrap());
            continue;
        }
        map.insert(key, "true".to_string());
    }
    if map.contains_key("h") || map.contains_key("help") {
        println!("{usage}");
        std::process::exit(0);
    }
    map
}

/// Read a hex string ("40 00 03 00 10 01" or "400003001001") into bytes.
#[allow(dead_code)] // used only by the virtual-nci path
pub fn parse_hex(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}
