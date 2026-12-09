use std::{fmt::Write as _, path::Path};

use ccusage_core::{Result, cli_error, format_currency, format_number};

use super::{ModelRow, RequestRow, SessionReport, TokenBreakdown, format_permille, format_ratio};

const SERIES_CLASSES: [&str; 8] = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
const PAST_SERIES_CLASS: &str = "cx";

const STYLE: &str = "\
:root{color-scheme:light dark;--bg:#f6f7f9;--card:#fff;--text:#1d2530;--muted:#657084;--line:#e3e7ee;--track:#e9edf3;\
--c0:#257de0;--c1:#f47230;--c2:#00b894;--c3:#f2a600;--c4:#ee7fac;--c5:#008a17;--c6:#6a4ce2;--c7:#ec4647}\
@media(prefers-color-scheme:dark){:root{--bg:#12161c;--card:#1b212b;--text:#e6eaf0;--muted:#97a2b5;--line:#2b3340;--track:#2b3340;\
--c0:#338ced;--c1:#e76624;--c2:#00a888;--c3:#d28e05;--c4:#e24d8b;--c5:#0aac23;--c6:#9887ef;--c7:#eb6263}}\
*{box-sizing:border-box}\
body{margin:0;padding:32px 16px;background:var(--bg);color:var(--text);font:15px/1.5 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif}\
main{max-width:1200px;margin:0 auto}\
h1{margin:0;font-size:24px}\
h2{margin:0 0 12px;font-size:16px}\
.name{margin:4px 0 0;font-size:16px;font-weight:600;word-break:break-word}\
.id{margin:4px 0 24px;color:var(--muted);font-family:ui-monospace,Menlo,Consolas,monospace;word-break:break-all}\
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:12px;margin-bottom:16px}\
.card,section{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:16px}\
section{margin-bottom:16px;overflow-x:auto}\
.label{color:var(--muted);font-size:12px;text-transform:uppercase;letter-spacing:.04em}\
.value{margin-top:4px;font-size:22px;font-weight:600;font-variant-numeric:tabular-nums}\
.split{display:flex;height:14px;border-radius:7px;overflow:hidden;background:var(--track);margin:0 0 16px}\
.split div{height:100%}\
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}\
th,td{padding:8px 8px;border-bottom:1px solid var(--line);text-align:right;white-space:nowrap}\
th{color:var(--muted);font-size:12px;font-weight:600;text-transform:uppercase;letter-spacing:.04em}\
th:first-child,td:first-child,.left{text-align:left}\
tbody tr:last-child td,tfoot td{border-bottom:0}\
tfoot td{font-weight:600;border-top:2px solid var(--line)}\
.model{display:inline-flex;align-items:center;gap:8px;font-family:ui-monospace,Menlo,Consolas,monospace}\
.dot{width:10px;height:10px;border-radius:50%;flex:none}\
.share{display:flex;align-items:center;gap:8px;justify-content:flex-end}\
.bar{width:88px;height:10px;border-radius:5px;background:var(--track);overflow:hidden}\
.bar div{height:100%}\
.note{margin:12px 0 0;color:var(--muted);font-size:13px}\
.c0{background:var(--c0)}.c1{background:var(--c1)}.c2{background:var(--c2)}.c3{background:var(--c3)}.c4{background:var(--c4)}.c5{background:var(--c5)}\
.c6{background:var(--c6)}.c7{background:var(--c7)}.cx{background:var(--muted)}";

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn palette_class(index: usize) -> &'static str {
    SERIES_CLASSES
        .get(index)
        .copied()
        .unwrap_or(PAST_SERIES_CLASS)
}

fn card(label: &str, value: &str) -> String {
    format!(
        "<div class=\"card\"><div class=\"label\">{label}</div><div class=\"value\">{}</div></div>",
        escape_html(value)
    )
}

fn model_cells(tokens: &TokenBreakdown) -> String {
    format!(
        "<td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
        format_number(tokens.input),
        format_number(tokens.output),
        format_number(tokens.cache_creation),
        format_number(tokens.cache_read),
        format_number(tokens.total),
        format_ratio(tokens.cache_read_ratio()),
    )
}

fn share_cell(permille: u32, index: usize) -> String {
    format!(
        "<td><div class=\"share\"><div class=\"bar\"><div class=\"{}\" style=\"width:{}\"></div></div><span>{}</span></div></td>",
        palette_class(index),
        format_permille(permille),
        format_permille(permille),
    )
}

fn model_row(row: &ModelRow, index: usize, with_cost: bool, shows_agent: bool) -> String {
    let mut html = String::from("<tr>");
    if shows_agent {
        let _ = write!(
            html,
            "<td>{}</td><td class=\"left\">",
            escape_html(row.agent)
        );
    } else {
        html.push_str("<td>");
    }
    let _ = write!(
        html,
        "<span class=\"model\"><span class=\"dot {}\"></span>{}</span></td>{}",
        palette_class(index),
        escape_html(&row.model),
        model_cells(&row.tokens),
    );
    if with_cost {
        let _ = write!(
            html,
            "<td>{}</td>{}",
            format_currency(row.cost),
            share_cell(row.cost_share_permille, index)
        );
    }
    html.push_str("</tr>");
    html
}

fn models_section(report: &SessionReport, with_cost: bool) -> String {
    let shows_agent = report.scope.shows_agent();
    let mut html = String::from("<section><h2>Models</h2>");
    if with_cost {
        html.push_str("<div class=\"split\">");
        for (index, row) in report.models.iter().enumerate() {
            let label = if shows_agent {
                format!("{} {}", row.agent, row.model)
            } else {
                row.model.clone()
            };
            let _ = write!(
                html,
                "<div class=\"{}\" style=\"width:{}\" title=\"{}\"></div>",
                palette_class(index),
                format_permille(row.cost_share_permille),
                escape_html(&label),
            );
        }
        html.push_str("</div>");
    }
    html.push_str(if shows_agent {
        "<table><thead><tr><th>Agent</th><th class=\"left\">Model</th>"
    } else {
        "<table><thead><tr><th>Model</th>"
    });
    html.push_str(
        "<th>Input</th><th>Output</th><th>Cache create</th><th>Cache read</th><th>Total tokens</th><th>Cache read %</th>",
    );
    if with_cost {
        html.push_str("<th>Cost (USD)</th><th>Cost share</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for (index, row) in report.models.iter().enumerate() {
        html.push_str(&model_row(row, index, with_cost, shows_agent));
    }
    html.push_str("</tbody><tfoot><tr><td>Total</td>");
    if shows_agent {
        html.push_str("<td></td>");
    }
    html.push_str(&model_cells(&report.totals.tokens));
    if with_cost {
        let share = report
            .models
            .iter()
            .map(|row| row.cost_share_permille)
            .sum::<u32>();
        let _ = write!(
            html,
            "<td>{}</td><td>{}</td>",
            format_currency(report.totals.cost),
            format_permille(share)
        );
    }
    html.push_str("</tr></tfoot></table>");
    let _ = write!(
        html,
        "<p class=\"note\">Cache read ratio is cache read / (input + cache create + cache read). Overall: {}.</p></section>",
        format_ratio(report.totals.tokens.cache_read_ratio())
    );
    html
}

fn request_row(rank: usize, request: &RequestRow, shows_agent: bool) -> String {
    let agent = if shows_agent {
        format!("<td class=\"left\">{}</td>", escape_html(request.agent))
    } else {
        String::new()
    };
    format!(
        "<tr><td>{rank}</td><td class=\"left\">{}</td>{agent}<td class=\"left\"><span class=\"model\">{}</span></td><td>{}</td><td>{}</td></tr>",
        escape_html(&request.timestamp),
        escape_html(&request.model),
        format_number(request.tokens.total),
        format_currency(request.cost),
    )
}

fn requests_section(report: &SessionReport) -> String {
    if report.top_requests.is_empty() {
        return String::new();
    }
    let shows_agent = report.scope.shows_agent();
    let agent = if shows_agent {
        "<th class=\"left\">Agent</th>"
    } else {
        ""
    };
    let mut html = format!(
        "<section><h2>Most expensive requests (top 5)</h2><table><thead><tr><th>Rank</th><th class=\"left\">Time</th>{agent}<th class=\"left\">Model</th><th>Total tokens</th><th>Cost (USD)</th></tr></thead><tbody>",
    );
    for (index, request) in report.top_requests.iter().enumerate() {
        html.push_str(&request_row(index + 1, request, shows_agent));
    }
    html.push_str("</tbody></table></section>");
    html
}

pub(super) fn render_session_report_html(report: &SessionReport, with_cost: bool) -> String {
    let heading = report.scope.heading();
    let subject = escape_html(&report.scope.subject());
    let name = report.scope.name().map_or_else(String::new, |name| {
        format!("<p class=\"name\">{}</p>\n", escape_html(name))
    });
    let mut cards = String::new();
    if with_cost {
        cards.push_str(&card("Total cost", &format_currency(report.totals.cost)));
    }
    cards.push_str(&card(
        "Total tokens",
        &format_number(report.totals.tokens.total),
    ));
    cards.push_str(&card(
        "Requests",
        &format_number(report.totals.requests as u64),
    ));
    cards.push_str(&card(
        "Cache read ratio",
        &format_ratio(report.totals.tokens.cache_read_ratio()),
    ));

    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
<title>{heading} - {subject}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n\
<h1>{heading}</h1>\n{name}<p class=\"id\">{subject}</p>\n\
<div class=\"cards\">{cards}</div>\n{}\n{}\n</main>\n</body>\n</html>\n",
        models_section(report, with_cost),
        requests_section(report),
    )
}

pub fn write_session_report_html(
    report: &SessionReport,
    with_cost: bool,
    path: &Path,
) -> Result<()> {
    std::fs::write(path, render_session_report_html(report, with_cost)).map_err(|error| {
        cli_error(format!(
            "Failed to write the HTML report to {}: {error}",
            path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{ReportScope, SessionTotals};
    use super::*;
    use crate::workspace::WorkspaceRoot;

    fn tokens(input: u64, output: u64, cache_creation: u64, cache_read: u64) -> TokenBreakdown {
        TokenBreakdown {
            input,
            output,
            cache_creation,
            cache_read,
            total: input + output + cache_creation + cache_read,
        }
    }

    fn report(model: &str) -> SessionReport {
        SessionReport {
            scope: ReportScope::Session {
                id: "session-a".to_string(),
                title: None,
            },
            totals: SessionTotals {
                tokens: tokens(100, 20, 0, 100),
                cost: 4.0,
                requests: 2,
            },
            models: vec![
                ModelRow {
                    agent: "Claude",
                    model: model.to_string(),
                    tokens: tokens(60, 10, 0, 100),
                    cost: 3.0,
                    cost_share_permille: 750,
                },
                ModelRow {
                    agent: "Codex",
                    model: "claude-sonnet-4".to_string(),
                    tokens: tokens(40, 10, 0, 0),
                    cost: 1.0,
                    cost_share_permille: 250,
                },
            ],
            top_requests: vec![RequestRow {
                agent: "Claude",
                timestamp: "2026-09-15 12:00:00".to_string(),
                model: model.to_string(),
                tokens: tokens(60, 10, 0, 100),
                cost: 3.0,
            }],
            unpriced_models: Default::default(),
            estimated_models: Default::default(),
        }
    }

    fn workspace_report() -> (SessionReport, String) {
        let root = WorkspaceRoot::parse(Path::new("workspace")).unwrap();
        let shown = root.to_string();
        let mut report = report("claude-opus-4");
        report.scope = ReportScope::Workspace { root };
        (report, shown)
    }

    #[test]
    fn escape_html_replaces_every_markup_character() {
        assert_eq!(
            escape_html(r#"<a href="x">Tom & 'Jerry'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &#39;Jerry&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn hostile_model_and_session_names_never_become_markup() {
        let mut hostile = report("<script>x</script>");
        hostile.scope = ReportScope::Session {
            id: "<img src=x onerror=alert(1)>".to_string(),
            title: None,
        };

        let html = render_session_report_html(&hostile, true);

        assert!(html.contains("&lt;script&gt;x&lt;/script&gt;"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
    }

    #[test]
    fn document_loads_nothing_and_runs_nothing() {
        let html = render_session_report_html(&report("claude-opus-4"), true);

        assert!(html.contains("default-src 'none'"));
        for external in ["<script", "<link", "<img", "http://", "https://", "url("] {
            assert!(!html.contains(external), "{external}");
        }
    }

    #[test]
    fn bars_are_sized_by_cost_share() {
        let html = render_session_report_html(&report("claude-opus-4"), true);

        assert!(html.contains("style=\"width:75.0%\""));
        assert!(html.contains("style=\"width:25.0%\""));
        assert!(html.contains("<span>75.0%</span>"));
        assert!(html.contains("<td>100.0%</td>"));
    }

    #[test]
    fn models_past_the_eighth_share_one_neutral_color() {
        let mut many = report("claude-opus-4");
        many.models = (0..9)
            .map(|index| ModelRow {
                agent: "Claude",
                model: format!("model-{index}"),
                tokens: tokens(1, 1, 0, 0),
                cost: 1.0,
                cost_share_permille: 111,
            })
            .collect();

        let html = render_session_report_html(&many, true);

        for (index, class) in ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "cx"]
            .into_iter()
            .enumerate()
        {
            let dot = format!("<span class=\"dot {class}\"></span>model-{index}");
            assert!(html.contains(&dot), "{dot}");
            let rule = format!(".{class}{{background:");
            assert!(html.contains(&rule), "{rule}");
        }
    }

    #[test]
    fn cache_read_ratio_is_shown_per_model_and_overall() {
        let html = render_session_report_html(&report("claude-opus-4"), true);

        assert!(html.contains("<td>62.5%</td>"));
        assert!(html.contains("Overall: 50.0%."));
    }

    #[test]
    fn total_tokens_include_tokens_outside_the_four_columns() {
        let mut reasoning = report("claude-opus-4");
        reasoning.models[1].tokens.total = 75;
        reasoning.totals.tokens.total = 245;

        let html = render_session_report_html(&reasoning, true);

        assert!(html.contains("<th>Cache read</th><th>Total tokens</th><th>Cache read %</th>"));
        assert!(
            html.contains("<td>40</td><td>10</td><td>0</td><td>0</td><td>75</td><td>0.0%</td>")
        );
        assert!(
            html.contains(
                "<td>100</td><td>20</td><td>0</td><td>100</td><td>245</td><td>50.0%</td>"
            )
        );
    }

    #[test]
    fn without_cost_the_document_has_no_money_and_no_request_table() {
        let mut free = report("claude-opus-4");
        free.top_requests.clear();

        let html = render_session_report_html(&free, false);

        assert!(!html.contains('$'));
        assert!(!html.contains("Cost"));
        assert!(!html.contains("class=\"bar\""));
        assert!(!html.contains("Most expensive requests"));
    }

    #[test]
    fn workspace_reports_name_the_root_and_the_agent_of_each_row() {
        let (report, root) = workspace_report();

        let html = render_session_report_html(&report, true);

        assert!(html.contains(&format!(
            "<title>Workspace Usage Report - {}</title>",
            escape_html(&root)
        )));
        assert!(html.contains("<th>Agent</th><th class=\"left\">Model</th>"));
        assert!(html.contains("<td>Claude</td><td class=\"left\"><span class=\"model\">"));
        assert!(html.contains("<td>Codex</td>"));
        assert!(html.contains("<td>Total</td><td></td>"));
        assert!(html.contains("<th class=\"left\">Agent</th><th class=\"left\">Model</th>"));
        assert!(html.contains("title=\"Codex claude-sonnet-4\""));
        assert!(!html.contains("Claude Code Session Report"));
    }

    #[test]
    fn session_reports_have_no_agent_column() {
        let html = render_session_report_html(&report("claude-opus-4"), true);

        assert!(!html.contains("Agent"));
        assert!(!html.contains("Codex"));
    }
}
