//! Local, offline grammar and spelling checks with Harper.
//!
//! Runs on the field-watcher thread. Nothing here touches the network.

use harper_core::linting::{LintGroup, Linter, Suggestion};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Longest text we check (characters). Longer fields are skipped.
pub const MAX_CHARS: usize = 20_000;
const MAX_ISSUES: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Fix {
    /// Short text for the button.
    pub label: String,
    /// Text that replaces the issue's span.
    pub replacement: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub id: u32,
    /// Character offsets into the checked text (end exclusive).
    pub start: usize,
    pub end: usize,
    pub kind: String,
    pub message: String,
    pub original: String,
    pub fixes: Vec<Fix>,
}

/// User settings for live checking, saved as `checker.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckerPrefs {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub dictionary: Vec<String>,
}

fn yes() -> bool {
    true
}

impl Default for CheckerPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            dictionary: vec![],
        }
    }
}

fn prefs_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_config_dir().ok()?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("checker.json"))
}

pub fn load_prefs(app: &AppHandle) -> CheckerPrefs {
    prefs_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_prefs(app: &AppHandle, prefs: &CheckerPrefs) -> Result<(), String> {
    let path = prefs_path(app).ok_or("No config folder")?;
    let raw = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

pub struct Checker {
    linter: LintGroup,
    dictionary: HashSet<String>,
    /// Issues dismissed this session, keyed by "message|original".
    ignored: HashSet<String>,
}

impl Checker {
    pub fn new(dictionary: &[String]) -> Self {
        let linter = LintGroup::new_curated(FstDictionary::curated(), Dialect::American);
        let mut checker = Self {
            linter,
            dictionary: HashSet::new(),
            ignored: HashSet::new(),
        };
        checker.set_dictionary(dictionary);
        checker
    }

    pub fn set_dictionary(&mut self, words: &[String]) {
        self.dictionary = words.iter().map(|w| w.to_lowercase()).collect();
    }

    pub fn ignore(&mut self, issue: &Issue) {
        self.ignored.insert(ignore_key(&issue.message, &issue.original));
    }

    pub fn check(&mut self, text: &str) -> Vec<Issue> {
        let chars: Vec<char> = text.chars().collect();
        let document = Document::new_plain_english_curated(text);
        let mut lints = self.linter.lint(&document);
        lints.sort_by_key(|l| l.span.start);

        let mut issues = Vec::new();
        for lint in lints {
            let (start, end) = (lint.span.start, lint.span.end.min(chars.len()));
            if start >= end {
                continue;
            }
            let original: String = chars[start..end].iter().collect();
            if self.dictionary.contains(&original.to_lowercase())
                || self.ignored.contains(&ignore_key(&lint.message, &original))
            {
                continue;
            }
            let fixes = lint
                .suggestions
                .iter()
                .map(|s| to_fix(s, &original))
                .filter(|f| f.replacement != original)
                .take(4)
                .collect();
            issues.push(Issue {
                id: issues.len() as u32,
                start,
                end,
                kind: lint.lint_kind.to_string(),
                message: lint.message,
                original,
                fixes,
            });
            if issues.len() >= MAX_ISSUES {
                break;
            }
        }
        issues
    }
}

fn ignore_key(message: &str, original: &str) -> String {
    format!("{message}|{original}")
}

fn to_fix(s: &Suggestion, original: &str) -> Fix {
    match s {
        Suggestion::ReplaceWith(chars) => {
            let r: String = chars.iter().collect();
            Fix {
                label: r.clone(),
                replacement: r,
            }
        }
        Suggestion::InsertAfter(chars) => {
            let ins: String = chars.iter().collect();
            Fix {
                label: format!("{original}{ins}"),
                replacement: format!("{original}{ins}"),
            }
        }
        Suggestion::Remove => Fix {
            label: format!("Remove “{}”", original.trim()),
            replacement: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_spelling_and_grammar() {
        let mut c = Checker::new(&[]);
        let issues = c.check("their going too the stor tommorow to by som bred.");
        assert!(issues.len() >= 3, "got {issues:?}");
        assert!(issues.iter().any(|i| i.original == "tommorow"));
    }

    #[test]
    fn dictionary_words_are_skipped() {
        let mut c = Checker::new(&["Quillmark".into()]);
        assert!(c.check("I work at Quillmark.").iter().all(|i| i.original != "Quillmark"));
    }
}
