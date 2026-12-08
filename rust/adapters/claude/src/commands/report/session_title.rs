use std::{fs::File, io::BufRead, io::BufReader, path::Path};

use memchr::memmem;
use serde::Deserialize;

use crate::{
    Diagnostics,
    paths::{claude_paths, containing_projects_root, extract_session_parts, projects_roots},
};

const READ_BUFFER_BYTES: usize = 1 << 20;

#[derive(Debug, Default, PartialEq, Eq)]
struct SessionTitles {
    custom: Option<String>,
    ai: Option<String>,
}

impl SessionTitles {
    fn merge(&mut self, other: Self) {
        self.custom = other.custom.or(self.custom.take());
        self.ai = other.ai.or(self.ai.take());
    }

    fn best(self) -> Option<String> {
        self.custom.or(self.ai)
    }
}

#[derive(Deserialize)]
struct TitleLine {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
    #[serde(rename = "aiTitle")]
    ai_title: Option<String>,
}

pub(super) fn read_session_title(session_ids: &[&str]) -> Option<String> {
    let paths = claude_paths().ok()?;
    let roots = projects_roots(&paths);
    let diagnostics = Diagnostics::new("claude");
    let mut titles = SessionTitles::default();
    crate::paths::visit_usage_files(
        &paths,
        None,
        &mut |file| {
            if !is_session_transcript(&file, containing_projects_root(&file, &roots), session_ids) {
                return;
            }
            if let Ok(opened) = File::open(&file) {
                titles.merge(scan_titles(BufReader::with_capacity(
                    READ_BUFFER_BYTES,
                    opened,
                )));
            }
        },
        &diagnostics,
    );
    titles.best()
}

fn is_session_transcript(file: &Path, root: Option<&Path>, session_ids: &[&str]) -> bool {
    let is_subagent = file
        .components()
        .any(|part| part.as_os_str() == "subagents");
    !is_subagent && session_ids.contains(&extract_session_parts(file, root).0.as_str())
}

fn scan_titles(mut reader: impl BufRead) -> SessionTitles {
    let custom_marker = memmem::Finder::new(b"\"custom-title\"");
    let ai_marker = memmem::Finder::new(b"\"ai-title\"");
    let mut titles = SessionTitles::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return titles,
            Ok(_) => {}
        }
        if custom_marker.find(&line).is_none() && ai_marker.find(&line).is_none() {
            continue;
        }
        let Ok(parsed) = serde_json::from_slice::<TitleLine>(&line) else {
            continue;
        };
        let (slot, value) = match parsed.kind.as_str() {
            "custom-title" => (&mut titles.custom, parsed.custom_title),
            "ai-title" => (&mut titles.ai, parsed.ai_title),
            _ => continue,
        };
        if let Some(value) = value
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            *slot = Some(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn titles(text: &str) -> Option<String> {
        scan_titles(Cursor::new(text)).best()
    }

    #[test]
    fn the_name_the_user_chose_beats_the_generated_one() {
        let text = r#"{"type":"ai-title","aiTitle":"Generated","sessionId":"s"}
{"type":"custom-title","customTitle":"Mine","sessionId":"s"}
{"type":"ai-title","aiTitle":"Generated later","sessionId":"s"}
"#;

        assert_eq!(titles(text).as_deref(), Some("Mine"));
    }

    #[test]
    fn the_last_title_of_a_kind_wins() {
        let text = r#"{"type":"custom-title","customTitle":"First","sessionId":"s"}
{"type":"custom-title","customTitle":"Second","sessionId":"s"}
"#;

        assert_eq!(titles(text).as_deref(), Some("Second"));
    }

    #[test]
    fn the_generated_title_is_used_without_a_chosen_one() {
        let text = "{\"type\":\"ai-title\",\"aiTitle\":\"  Generated  \",\"sessionId\":\"s\"}";

        assert_eq!(titles(text).as_deref(), Some("Generated"));
    }

    #[test]
    fn a_blank_title_does_not_replace_an_earlier_one() {
        let text = r#"{"type":"custom-title","customTitle":"Kept","sessionId":"s"}
{"type":"custom-title","customTitle":"   ","sessionId":"s"}
"#;

        assert_eq!(titles(text).as_deref(), Some("Kept"));
    }

    #[test]
    fn text_that_only_mentions_a_title_marker_is_not_a_title() {
        let text = r#"{"type":"user","message":{"content":"the \"custom-title\" line"},"sessionId":"s"}
not json with "ai-title" in it
"#;

        assert_eq!(titles(text), None);
    }

    #[test]
    fn a_transcript_without_titles_has_no_name() {
        assert_eq!(titles(""), None);
        assert_eq!(titles("{\"type\":\"assistant\"}\n"), None);
    }
}
