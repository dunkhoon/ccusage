#![cfg(test)]

use std::process::{Command, Output};

use ccusage_test_support::{Fixture, instant};

mod support;

const SONNET: &str = "claude-sonnet-4-20250514";
const OPUS: &str = "claude-opus-4-20250514";

struct Folders {
    root: String,
    subfolder: String,
    sibling: String,
    outside: String,
}

impl Folders {
    fn new(fixture: &Fixture) -> Self {
        let folder = |names: &[&str]| {
            let mut path = fixture.root().join("work");
            path.extend(names);
            path.to_string_lossy().into_owned()
        };
        Self {
            root: folder(&["TR"]),
            subfolder: folder(&["TR", "Client"]),
            sibling: folder(&["TR2"]),
            outside: folder(&["TT"]),
        }
    }
}

#[derive(Clone, Copy)]
struct Request<'a> {
    timestamp: &'a str,
    session: &'a str,
    id: &'a str,
    model: &'a str,
    cost: f64,
    tokens: [u64; 2],
    cwd: Option<&'a str>,
}

impl<'a> Request<'a> {
    fn new(
        session: &'a str,
        id: &'a str,
        model: &'a str,
        cost: f64,
        tokens: [u64; 2],
        cwd: Option<&'a str>,
    ) -> Self {
        Self {
            timestamp: "2026-09-15T10:00:00Z",
            session,
            id,
            model,
            cost,
            tokens,
            cwd,
        }
    }

    fn at(self, timestamp: &'a str) -> Self {
        Self { timestamp, ..self }
    }

    fn line(&self) -> serde_json::Value {
        let [input, output] = self.tokens;
        let mut line = serde_json::json!({
            "timestamp": self.timestamp,
            "sessionId": self.session,
            "requestId": format!("request-{}", self.id),
            "costUSD": self.cost,
            "message": {
                "id": format!("message-{}", self.id),
                "model": self.model,
                "usage": { "input_tokens": input, "output_tokens": output },
            },
        });
        if let Some(cwd) = self.cwd {
            line["cwd"] = cwd.into();
        }
        line
    }
}

fn write_session(fixture: &Fixture, path: &str, requests: &[Request<'_>]) {
    let lines = requests
        .iter()
        .map(|request| request.line().to_string())
        .collect::<Vec<_>>();
    fixture.write_file(path, lines.join("\n"));
}

fn command(fixture: &Fixture) -> Command {
    let mut command = support::hermetic_command(fixture.root());
    command
        .env("CLAUDE_CONFIG_DIR", fixture.root())
        .env("CODEX_HOME", fixture.path("codex"))
        .env("COLUMNS", "200");
    command
}

fn opencode_command(fixture: &Fixture) -> Command {
    let mut command = command(fixture);
    command.env("OPENCODE_DATA_DIR", fixture.path("opencode"));
    command
}

fn workspace_output_from(mut command: Command, root: &str, extra: &[&str]) -> Output {
    command
        .args(["session", "--workspace", root])
        .args(["--mode", "display", "--offline", "--timezone", "UTC"])
        .args(extra)
        .output()
        .unwrap()
}

fn workspace_output(fixture: &Fixture, root: &str, extra: &[&str]) -> Output {
    workspace_output_from(command(fixture), root, extra)
}

fn workspace_report_from(command: Command, root: &str, extra: &[&str]) -> String {
    let output = workspace_output_from(command, root, &[&["--report"], extra].concat());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn workspace_report(fixture: &Fixture, root: &str, extra: &[&str]) -> String {
    workspace_report_from(command(fixture), root, extra)
}

fn opencode_database(fixture: &Fixture, sessions: &[(&str, &str)]) -> sqlite::Connection {
    fixture.create_dir_all("projects");
    let directory = fixture.create_dir_all("opencode");
    let db = sqlite::open(directory.join("opencode.db")).unwrap();
    db.execute("CREATE TABLE session (id TEXT PRIMARY KEY, directory TEXT)")
        .unwrap();
    for (id, directory) in sessions {
        let mut statement = db
            .prepare("INSERT INTO session (id, directory) VALUES (?1, ?2)")
            .unwrap();
        statement.bind((1, *id)).unwrap();
        statement.bind((2, *directory)).unwrap();
        statement.next().unwrap();
    }
    db
}

struct OpenCodeMessage<'a> {
    id: &'a str,
    session: &'a str,
    timestamp: &'a str,
    model: &'a str,
    cost: f64,
    tokens: [u64; 2],
}

fn insert_opencode_messages(db: &sqlite::Connection, messages: &[OpenCodeMessage<'_>]) {
    db.execute(
        "CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT, \
         time_created INTEGER NOT NULL DEFAULT 0, data TEXT)",
    )
    .unwrap();
    for message in messages {
        let created = instant(message.timestamp).millis();
        let [input, output] = message.tokens;
        let data = serde_json::json!({
            "providerID": "anthropic",
            "modelID": message.model,
            "time": { "created": created },
            "tokens": { "input": input, "output": output },
            "cost": message.cost,
        })
        .to_string();
        let mut statement = db
            .prepare(
                "INSERT INTO message (id, session_id, time_created, data) \
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .unwrap();
        statement.bind((1, message.id)).unwrap();
        statement.bind((2, message.session)).unwrap();
        statement.bind((3, created)).unwrap();
        statement.bind((4, data.as_str())).unwrap();
        statement.next().unwrap();
    }
}

fn insert_opencode_session_message(
    db: &sqlite::Connection,
    id: &str,
    session: &str,
    timestamp: &str,
    data: &str,
) {
    db.execute(
        "CREATE TABLE IF NOT EXISTS session_message (id TEXT PRIMARY KEY, session_id TEXT, \
         type TEXT, seq INTEGER NOT NULL DEFAULT 0, time_created INTEGER, data TEXT)",
    )
    .unwrap();
    let mut statement = db
        .prepare(
            "INSERT INTO session_message (id, session_id, type, time_created, data) \
             VALUES (?1, ?2, 'assistant', ?3, ?4)",
        )
        .unwrap();
    statement.bind((1, id)).unwrap();
    statement.bind((2, session)).unwrap();
    statement.bind((3, instant(timestamp).millis())).unwrap();
    statement.bind((4, data)).unwrap();
    statement.next().unwrap();
}

fn report_without_temporary_root(report: &str) -> &str {
    let title_box_end = report.find('\u{256f}').expect("the report has a title box");
    let below = &report[title_box_end..];
    &below[below.find('\n').unwrap() + 1..]
}

#[derive(Debug, PartialEq)]
struct Total {
    tokens: u64,
    cost: String,
    requests: usize,
}

fn workspace_total(report: &str) -> Total {
    let line = report
        .lines()
        .find_map(|line| line.strip_prefix("Workspace total: "))
        .unwrap_or_else(|| panic!("no workspace total in {report}"));
    let parts = line.split(", ").collect::<Vec<_>>();
    let [tokens, cost, requests] = parts.as_slice() else {
        panic!("unexpected workspace total: {line}");
    };
    Total {
        tokens: tokens
            .trim_end_matches(" tokens")
            .replace(',', "")
            .parse()
            .unwrap(),
        cost: cost.to_string(),
        requests: requests.trim_end_matches(" requests").parse().unwrap(),
    }
}

fn total_of(requests: &[Request<'_>]) -> Total {
    Total {
        tokens: requests.iter().flat_map(|request| request.tokens).sum(),
        cost: format!(
            "${:.2}",
            requests.iter().map(|request| request.cost).sum::<f64>()
        ),
        requests: requests.len(),
    }
}

#[test]
fn workspace_report_counts_only_lines_under_the_root() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let root = Some(folders.root.as_str());
    let root_first = Request::new("session-root", "root-1", OPUS, 2.5, [100, 20], root);
    let root_subfolder = Request::new(
        "session-root",
        "root-2",
        SONNET,
        0.5,
        [40, 8],
        Some(&folders.subfolder),
    )
    .at("2026-09-15T10:05:00Z");
    let root_no_folder = Request::new("session-root", "root-3", SONNET, 7.0, [70, 7], None)
        .at("2026-09-15T10:10:00Z");
    write_session(
        &fixture,
        "projects/project-root/session-root.jsonl",
        &[root_first, root_subfolder, root_no_folder],
    );
    write_session(
        &fixture,
        "projects/project-sibling/session-sibling.jsonl",
        &[Request::new(
            "session-sibling",
            "sibling-1",
            OPUS,
            9.0,
            [900, 90],
            Some(&folders.sibling),
        )
        .at("2026-09-15T11:00:00Z")],
    );
    let switch_in = Request::new("session-switch", "switch-1", SONNET, 1.25, [60, 6], root)
        .at("2026-09-15T12:00:00Z");
    let switch_out = Request::new(
        "session-switch",
        "switch-2",
        OPUS,
        4.0,
        [400, 40],
        Some(&folders.outside),
    )
    .at("2026-09-15T12:05:00Z");
    let switch_back = Request::new("session-switch", "switch-3", OPUS, 1.75, [80, 16], root)
        .at("2026-09-15T12:10:00Z");
    write_session(
        &fixture,
        "projects/project-switch/session-switch.jsonl",
        &[switch_in, switch_out, switch_back],
    );

    let report = workspace_report(&fixture, &folders.root, &[]);

    assert!(
        report.contains(&format!("Workspace Usage Report - {}", folders.root)),
        "{report}"
    );
    assert_eq!(
        workspace_total(&report),
        total_of(&[root_first, root_subfolder, switch_in, switch_back]),
        "{report}"
    );
    for outside in ["$9.00", "$4.00", "$7.00"] {
        assert!(!report.contains(outside), "{outside} is outside: {report}");
    }
    insta::assert_snapshot!(report_without_temporary_root(&report));
}

#[test]
fn workspace_report_includes_subagent_transcripts() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let main = Request::new(
        "session-a",
        "main",
        OPUS,
        2.0,
        [100, 10],
        Some(&folders.root),
    );
    let subagent = Request::new(
        "session-a",
        "subagent",
        SONNET,
        0.5,
        [50, 5],
        Some(&folders.subfolder),
    )
    .at("2026-09-15T10:01:00Z");
    write_session(&fixture, "projects/project-a/session-a.jsonl", &[main]);
    let mut subagent_line = subagent.line();
    subagent_line["isSidechain"] = true.into();
    fixture.write_file(
        "projects/project-a/session-a/subagents/agent-a.jsonl",
        subagent_line.to_string(),
    );

    let report = workspace_report(&fixture, &folders.root, &[]);

    assert_eq!(
        workspace_total(&report),
        total_of(&[main, subagent]),
        "{report}"
    );
    assert!(report.contains(SONNET), "{report}");
}

#[test]
fn workspace_report_window_cuts_requests() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let request = |id, cost, timestamp| {
        Request::new("session-a", id, SONNET, cost, [10, 1], Some(&folders.root)).at(timestamp)
    };
    let inside = request("inside", 0.5, "2026-09-15T12:00:00Z");
    write_session(
        &fixture,
        "projects/project-a/session-a.jsonl",
        &[
            request("before", 3.0, "2026-09-14T23:30:00Z"),
            inside,
            request("after", 6.0, "2026-09-16T00:30:00Z"),
        ],
    );

    let report = workspace_report(
        &fixture,
        &folders.root,
        &["--since", "20260915", "--until", "20260915"],
    );

    assert_eq!(workspace_total(&report), total_of(&[inside]), "{report}");
    for cut in ["2026-09-14", "2026-09-16", "$3.00", "$6.00"] {
        assert!(
            !report.contains(cut),
            "{cut} is outside the window: {report}"
        );
    }
}

#[test]
fn workspace_report_html_has_agent_column() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_session(
        &fixture,
        "projects/project-a/session-a.jsonl",
        &[Request::new(
            "session-a",
            "a",
            OPUS,
            2.0,
            [100, 10],
            Some(&folders.root),
        )],
    );
    let path = fixture.path("w.html");

    let output = workspace_output(&fixture, &folders.root, &["--html", path.to_str().unwrap()]);

    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("Wrote HTML report to {}", path.display())),
        "{stderr}"
    );
    let html = std::fs::read_to_string(&path).unwrap();
    for needle in [
        "Workspace Usage Report",
        "<th>Agent</th>",
        "<td>Claude</td>",
        OPUS,
        "$2.00",
    ] {
        assert!(html.contains(needle), "{needle} is missing from {html}");
    }
}

#[test]
fn workspace_report_without_matches_prints_notice() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_session(
        &fixture,
        "projects/project-a/session-a.jsonl",
        &[Request::new(
            "session-a",
            "a",
            OPUS,
            2.0,
            [100, 10],
            Some(&folders.outside),
        )],
    );
    let path = fixture.path("w.html");

    let output = workspace_output(&fixture, &folders.root, &["--html", path.to_str().unwrap()]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("No usage found under {}", folders.root)),
        "{stderr}"
    );
    assert!(!path.exists(), "no HTML file is written");
}

#[test]
fn claude_workspace_total_matches_session_rows() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let sessions = [
        (
            "session-x",
            Some(folders.root.as_str()),
            [(OPUS, 2.25, [120, 12]), (SONNET, 0.5, [30, 3])],
        ),
        (
            "session-y",
            Some(folders.subfolder.as_str()),
            [(SONNET, 1.0, [60, 6]), (SONNET, 0.75, [45, 5])],
        ),
        (
            "session-z",
            Some(folders.sibling.as_str()),
            [(OPUS, 8.0, [800, 80]), (OPUS, 3.0, [300, 30])],
        ),
    ];
    let ids = ["first", "second"];
    for (session, cwd, requests) in sessions {
        let ids = ids.map(|id| format!("{session}-{id}"));
        let requests = requests
            .iter()
            .zip(&ids)
            .map(|(&(model, cost, tokens), id)| Request::new(session, id, model, cost, tokens, cwd))
            .collect::<Vec<_>>();
        write_session(
            &fixture,
            &format!("projects/project-{session}/{session}.jsonl"),
            &requests,
        );
    }

    let output = command(&fixture)
        .args(["claude", "session", "--json"])
        .args(["--mode", "display", "--offline", "--timezone", "UTC"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let under_root = rows["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| matches!(row["sessionId"].as_str(), Some("session-x" | "session-y")))
        .collect::<Vec<_>>();
    assert_eq!(under_root.len(), 2, "{rows}");
    let tokens = under_root
        .iter()
        .map(|row| row["totalTokens"].as_u64().unwrap())
        .sum::<u64>();
    let cost = under_root
        .iter()
        .map(|row| row["totalCost"].as_f64().unwrap())
        .sum::<f64>();

    let report = workspace_report(&fixture, &folders.root, &[]);

    assert_eq!(
        workspace_total(&report),
        Total {
            tokens,
            cost: format!("${cost:.2}"),
            requests: 4,
        },
        "{report}"
    );
}

#[test]
fn opencode_workspace_total_matches_session_rows() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let db = opencode_database(
        &fixture,
        &[
            ("session-x", &folders.root),
            ("session-y", &folders.subfolder),
            ("session-z", &folders.sibling),
        ],
    );
    insert_opencode_messages(
        &db,
        &[
            OpenCodeMessage {
                id: "x-1",
                session: "session-x",
                timestamp: "2026-09-15T10:00:00Z",
                model: SONNET,
                cost: 0.5,
                tokens: [100, 10],
            },
            OpenCodeMessage {
                id: "x-2",
                session: "session-x",
                timestamp: "2026-09-15T10:01:00Z",
                model: SONNET,
                cost: 1.25,
                tokens: [200, 20],
            },
            OpenCodeMessage {
                id: "y-1",
                session: "session-y",
                timestamp: "2026-09-15T10:02:00Z",
                model: OPUS,
                cost: 2.0,
                tokens: [300, 30],
            },
            OpenCodeMessage {
                id: "z-1",
                session: "session-z",
                timestamp: "2026-09-15T10:03:00Z",
                model: OPUS,
                cost: 9.0,
                tokens: [900, 90],
            },
        ],
    );
    insert_opencode_session_message(
        &db,
        "y-linked",
        "session-y",
        "2026-09-15T10:04:00Z",
        &format!(
            r#"{{"model":{{"id":"opus","providerID":"claude-agent"}},"content":[{{"type":"tool","native":{{"sessionID":"claude-transcript-removed"}}}}],"time":{{"created":{}}},"tokens":{{"input":999,"output":999}},"cost":9.0}}"#,
            instant("2026-09-15T10:04:00Z").millis()
        ),
    );
    drop(db);

    let output = opencode_command(&fixture)
        .args(["opencode", "session", "--json"])
        .args(["--mode", "display", "--offline", "--timezone", "UTC"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let under_root = rows["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| matches!(row["sessionId"].as_str(), Some("session-x" | "session-y")))
        .collect::<Vec<_>>();
    assert_eq!(under_root.len(), 2, "{rows}");
    let tokens = under_root
        .iter()
        .map(|row| row["totalTokens"].as_u64().unwrap())
        .sum::<u64>();
    let cost = under_root
        .iter()
        .map(|row| row["totalCost"].as_f64().unwrap())
        .sum::<f64>();
    let session_rows = Total {
        tokens,
        cost: format!("${cost:.2}"),
        requests: 4,
    };
    let with_linked_turn = Total {
        tokens: 110 + 220 + 330 + 1998,
        cost: "$12.75".to_string(),
        requests: 4,
    };
    assert_eq!(session_rows, with_linked_turn, "{rows}");

    let report = workspace_report_from(opencode_command(&fixture), &folders.root, &[]);

    assert_eq!(workspace_total(&report), session_rows, "{report}");
    assert!(report.contains("OpenCode"), "{report}");
}

fn write_claude_and_opencode_reasoning_turns(fixture: &Fixture, folders: &Folders) {
    write_session(
        fixture,
        "projects/project-a/claude-session.jsonl",
        &[Request::new(
            "claude-session",
            "claude-turn",
            OPUS,
            2.5,
            [100, 20],
            Some(&folders.root),
        )],
    );
    let db = opencode_database(fixture, &[("opencode-session", &folders.subfolder)]);
    insert_opencode_session_message(
        &db,
        "reasoning",
        "opencode-session",
        "2026-09-15T10:05:00Z",
        &format!(
            r#"{{"model":{{"id":"AquaLLM","providerID":"aquallm"}},"time":{{"created":{}}},"tokens":{{"input":300,"output":40,"reasoning":25,"cache":{{"read":1200,"write":60}}}},"cost":0.5}}"#,
            instant("2026-09-15T10:05:00Z").millis()
        ),
    );
}

#[test]
fn workspace_report_total_tokens_include_opencode_reasoning_tokens() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_claude_and_opencode_reasoning_turns(&fixture, &folders);

    let report = workspace_report_from(opencode_command(&fixture), &folders.root, &[]);

    let opencode_row = report
        .lines()
        .map(|line| line.split('\u{2502}').map(str::trim).collect::<Vec<_>>())
        .find(|cells| cells.get(1) == Some(&"OpenCode"))
        .unwrap_or_else(|| panic!("no OpenCode row in {report}"));
    assert_eq!(
        opencode_row[2..8],
        ["AquaLLM", "300", "40", "60", "1,200", "1,625"],
        "{report}"
    );
    assert_eq!(
        workspace_total(&report),
        Total {
            tokens: 120 + 1625,
            cost: "$3.00".to_string(),
            requests: 2,
        },
        "{report}"
    );
    insta::assert_snapshot!(report_without_temporary_root(&report));
}

#[test]
fn workspace_report_html_total_tokens_include_opencode_reasoning_tokens() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_claude_and_opencode_reasoning_turns(&fixture, &folders);
    let path = fixture.path("w.html");

    let output = workspace_output_from(
        opencode_command(&fixture),
        &folders.root,
        &["--html", path.to_str().unwrap()],
    );

    assert!(output.status.success(), "{output:?}");
    let html = std::fs::read_to_string(&path).unwrap();
    for needle in [
        "<th>Cache read</th><th>Total tokens</th><th>Cache read %</th>",
        "<td>OpenCode</td>",
        "<td>300</td><td>40</td><td>60</td><td>1,200</td><td>1,625</td>",
        "<td>100</td><td>20</td><td>0</td><td>0</td><td>120</td>",
    ] {
        assert!(html.contains(needle), "{needle} is missing from {html}");
    }
}

#[test]
fn workspace_report_counts_a_claude_agent_turn_once() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_session(
        &fixture,
        "projects/project-a/claude-session.jsonl",
        &[Request::new(
            "claude-session",
            "claude-turn",
            OPUS,
            2.0,
            [100, 20],
            Some(&folders.root),
        )],
    );
    let db = opencode_database(
        &fixture,
        &[
            ("claude-agent-session", &folders.root),
            ("opencode-session", &folders.root),
        ],
    );
    let created = instant("2026-09-15T10:00:00Z").millis();
    insert_opencode_session_message(
        &db,
        "linked",
        "claude-agent-session",
        "2026-09-15T10:00:00Z",
        &format!(
            r#"{{"model":{{"id":"opus","providerID":"claude-agent"}},"content":[{{"type":"tool","native":{{"sessionID":"claude-session"}}}}],"time":{{"created":{created}}},"tokens":{{"input":999,"output":999}},"cost":9.0}}"#
        ),
    );
    insert_opencode_session_message(
        &db,
        "plain",
        "opencode-session",
        "2026-09-15T10:01:00Z",
        &format!(
            r#"{{"model":{{"id":"claude-sonnet-4-20250514","providerID":"anthropic"}},"time":{{"created":{}}},"tokens":{{"input":10,"output":2}},"cost":0.5}}"#,
            instant("2026-09-15T10:01:00Z").millis()
        ),
    );
    drop(db);

    let report = workspace_report_from(opencode_command(&fixture), &folders.root, &[]);

    assert_eq!(
        workspace_total(&report),
        Total {
            tokens: 132,
            cost: "$2.50".to_string(),
            requests: 2,
        },
        "{report}"
    );
    assert!(report.contains("Claude"), "{report}");
    assert!(report.contains("OpenCode"), "{report}");
}

#[test]
fn workspace_report_notes_legacy_opencode_storage() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    fixture.create_dir_all("projects");
    fixture.write_file(
        "opencode/storage/message/session-a/msg-1.json",
        r#"{"id":"msg-1","sessionID":"session-a","providerID":"anthropic","modelID":"claude-sonnet-4-20250514","time":{"created":1767312000000},"tokens":{"input":1,"output":1}}"#,
    );

    let output = workspace_output_from(opencode_command(&fixture), &folders.root, &["--report"]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No usage found under"), "{stderr}");
    assert_eq!(
        stderr
            .matches("OpenCode data without a session folder cannot be matched")
            .count(),
        1,
        "{stderr}"
    );
}

#[test]
fn workspace_report_notes_legacy_opencode_storage_beside_a_database() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    let db = opencode_database(&fixture, &[("session-x", &folders.root)]);
    insert_opencode_messages(
        &db,
        &[OpenCodeMessage {
            id: "x-1",
            session: "session-x",
            timestamp: "2026-09-15T10:00:00Z",
            model: SONNET,
            cost: 0.5,
            tokens: [100, 10],
        }],
    );
    drop(db);
    fixture.write_file(
        "opencode/storage/message/session-a/msg-1.json",
        r#"{"id":"msg-1","sessionID":"session-a","providerID":"anthropic","modelID":"claude-sonnet-4-20250514","time":{"created":1767312000000},"tokens":{"input":1,"output":1}}"#,
    );

    let output = workspace_output_from(opencode_command(&fixture), &folders.root, &["--report"]);

    assert!(output.status.success(), "{output:?}");
    let report = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        workspace_total(&report),
        Total {
            tokens: 110,
            cost: "$0.50".to_string(),
            requests: 1,
        },
        "{report}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr
            .matches("OpenCode data without a session folder cannot be matched")
            .count(),
        1,
        "{stderr}"
    );
}

#[test]
fn workspace_report_does_not_note_an_empty_opencode_database() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    fixture.create_dir_all("projects");
    fixture.write_file("opencode/opencode.db", "");

    let output = workspace_output_from(opencode_command(&fixture), &folders.root, &["--report"]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No usage found under"), "{stderr}");
    assert!(
        !stderr.contains("OpenCode data without a session folder"),
        "{stderr}"
    );
}

fn codex_meta(timestamp: &str, id: &str, parent: Option<&str>, cwd: &str) -> String {
    let mut payload = serde_json::json!({ "id": id, "cwd": cwd });
    if let Some(parent) = parent {
        payload["forked_from_id"] = parent.into();
    }
    serde_json::json!({ "timestamp": timestamp, "type": "session_meta", "payload": payload })
        .to_string()
}

fn codex_request(timestamp: &str, last: [u64; 3], total: [u64; 3]) -> String {
    let usage = |[input, cached, output]: [u64; 3]| {
        serde_json::json!({
            "input_tokens": input,
            "cached_input_tokens": cached,
            "output_tokens": output,
            "total_tokens": input + output,
        })
    };
    serde_json::json!({
        "timestamp": timestamp,
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "model": "gpt-5",
                "last_token_usage": usage(last),
                "total_token_usage": usage(total),
            },
        },
    })
    .to_string()
}

#[test]
fn codex_workspace_total_matches_session_rows() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    fixture.create_dir_all("projects");
    let rollout = |name: &str, lines: &[String]| {
        fixture.write_file(
            format!("codex/sessions/2026/09/15/rollout-2026-09-15T{name}.jsonl"),
            lines.join("\n"),
        );
        format!("2026/09/15/rollout-2026-09-15T{name}")
    };
    let subfolder = rollout(
        "09-00-00-subfolder",
        &[
            codex_meta(
                "2026-09-15T09:00:00Z",
                "subfolder",
                None,
                &folders.subfolder,
            ),
            codex_request(
                "2026-09-15T09:01:00Z",
                [200_000, 40_000, 2_000],
                [200_000, 40_000, 2_000],
            ),
            codex_request(
                "2026-09-15T09:02:00Z",
                [120_000, 0, 1_200],
                [320_000, 40_000, 3_200],
            ),
            codex_request(
                "2026-09-15T15:30:00Z",
                [30_000, 0, 300],
                [350_000, 40_000, 3_500],
            ),
        ],
    );
    let sibling = rollout(
        "09-30-00-sibling",
        &[
            codex_meta("2026-09-15T09:30:00Z", "sibling", None, &folders.sibling),
            codex_request(
                "2026-09-15T09:31:00Z",
                [250_000, 0, 2_500],
                [250_000, 0, 2_500],
            ),
        ],
    );
    let parent_meta = codex_meta("2026-09-15T10:00:00Z", "parent", None, &folders.outside);
    let parent_first =
        |timestamp| codex_request(timestamp, [100_000, 0, 1_000], [100_000, 0, 1_000]);
    let parent = rollout(
        "10-00-00-parent",
        &[
            parent_meta.clone(),
            parent_first("2026-09-15T10:01:00Z"),
            codex_request(
                "2026-09-15T10:30:00Z",
                [50_000, 0, 500],
                [150_000, 0, 1_500],
            ),
        ],
    );
    let fork = rollout(
        "10-15-00-fork",
        &[
            codex_meta(
                "2026-09-15T10:15:00Z",
                "fork",
                Some("parent"),
                &folders.root,
            ),
            parent_meta,
            parent_first("2026-09-15T10:15:00Z"),
            codex_request(
                "2026-09-15T10:30:00Z",
                [64_000, 0, 640],
                [164_000, 0, 1_640],
            ),
        ],
    );

    let codex = |args: &[&[&str]]| {
        let output = command(&fixture)
            .env("CODEX_HOME", fixture.path("codex"))
            .args(args.concat())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let calculate = ["--mode", "calculate", "--offline"];
    let session_rows = |window: &[&str]| {
        let rows = codex(&[&["codex", "session", "--json"], &calculate, window]);
        let rows: serde_json::Value = serde_json::from_str(&rows).unwrap();
        rows["sessions"].as_array().unwrap().clone()
    };
    let rows = session_rows(&["--timezone", "UTC"]);
    let mut sessions = rows
        .iter()
        .map(|row| row["sessionId"].as_str().unwrap())
        .collect::<Vec<_>>();
    sessions.sort_unstable();
    assert_eq!(
        sessions,
        [&subfolder, &sibling, &parent, &fork].map(String::as_str)
    );
    let fork_row = rows.iter().find(|row| row["sessionId"] == fork.as_str());
    assert_eq!(fork_row.unwrap()["totalTokens"], 64_640, "{rows:?}");
    let workspace = ["session", "--workspace", folders.root.as_str(), "--report"];

    let workspace_matches_rows = |window: &[&str], requests| {
        let rows = session_rows(window);
        let under_root = rows
            .iter()
            .filter(|row| {
                row["sessionId"] == subfolder.as_str() || row["sessionId"] == fork.as_str()
            })
            .collect::<Vec<_>>();
        let tokens = under_root
            .iter()
            .map(|row| row["totalTokens"].as_u64().unwrap())
            .sum::<u64>();
        let cost = under_root
            .iter()
            .map(|row| row["costUSD"].as_f64().unwrap())
            .sum::<f64>();
        assert!(cost >= 0.01, "{rows:?}");

        let report = codex(&[&workspace, &calculate, window]);

        assert_eq!(
            workspace_total(&report),
            Total {
                tokens,
                cost: format!("${cost:.2}"),
                requests,
            },
            "{window:?}: {report}"
        );
        assert!(
            report
                .lines()
                .any(|line| line.contains("Codex") && line.contains("gpt-5")),
            "{report}"
        );
        tokens
    };
    let codex_tokens = workspace_matches_rows(&["--timezone", "UTC"], 4);
    workspace_matches_rows(&["--timezone", "Asia/Seoul", "--since", "20260916"], 1);
    workspace_matches_rows(&["--timezone", "Asia/Seoul", "--until", "20260915"], 3);

    let claude = Request::new(
        "session-a",
        "a",
        OPUS,
        2.0,
        [100, 10],
        Some(&folders.subfolder),
    );
    write_session(&fixture, "projects/project-a/session-a.jsonl", &[claude]);
    let display = ["--mode", "display", "--offline", "--timezone", "UTC"];
    let path = fixture.path("w.html");

    let report = codex(&[&workspace, &display]);
    codex(&[&workspace, &display, &["--html", path.to_str().unwrap()]]);

    assert_eq!(
        workspace_total(&report),
        Total {
            tokens: codex_tokens + 110,
            cost: "$2.00".into(),
            requests: 5,
        },
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line.contains("Codex") && line.contains("gpt-5") && line.contains("$0.00")),
        "{report}"
    );
    let html = std::fs::read_to_string(&path).unwrap();
    for needle in ["<td>Claude</td>", "<td>Codex</td>", "gpt-5", OPUS] {
        assert!(html.contains(needle), "{needle} is missing from {html}");
    }
}

#[test]
fn workspace_report_snapshot_with_claude_and_codex_rows() {
    let fixture = Fixture::new();
    let folders = Folders::new(&fixture);
    write_session(
        &fixture,
        "projects/project-claude/session-claude.jsonl",
        &[Request::new(
            "session-claude",
            "claude-1",
            OPUS,
            2.0,
            [100, 10],
            Some(&folders.root),
        )],
    );
    let rollout = |name: &str, lines: &[String]| {
        fixture.write_file(
            format!("codex/sessions/2026/09/15/rollout-2026-09-15T{name}.jsonl"),
            lines.join("\n"),
        );
    };
    rollout(
        "09-00-00-root",
        &[
            codex_meta("2026-09-15T09:00:00Z", "root", None, &folders.subfolder),
            codex_request(
                "2026-09-15T09:01:00Z",
                [200_000, 40_000, 2_000],
                [200_000, 40_000, 2_000],
            ),
        ],
    );
    let parent_meta = codex_meta("2026-09-15T10:00:00Z", "parent", None, &folders.outside);
    let parent_first =
        |timestamp| codex_request(timestamp, [100_000, 0, 1_000], [100_000, 0, 1_000]);
    rollout(
        "10-00-00-parent",
        &[
            parent_meta.clone(),
            parent_first("2026-09-15T10:01:00Z"),
            codex_request(
                "2026-09-15T10:30:00Z",
                [50_000, 0, 500],
                [150_000, 0, 1_500],
            ),
        ],
    );
    rollout(
        "10-15-00-fork",
        &[
            codex_meta(
                "2026-09-15T10:15:00Z",
                "fork",
                Some("parent"),
                &folders.root,
            ),
            parent_meta,
            parent_first("2026-09-15T10:15:00Z"),
            codex_request(
                "2026-09-15T10:30:00Z",
                [64_000, 0, 640],
                [164_000, 0, 1_640],
            ),
        ],
    );

    let report = workspace_report(&fixture, &folders.root, &[]);

    assert_eq!(
        workspace_total(&report),
        Total {
            tokens: 110 + 202_000 + 64_640,
            cost: "$2.00".into(),
            requests: 3,
        },
        "{report}"
    );
    insta::assert_snapshot!(report_without_temporary_root(&report));
}
