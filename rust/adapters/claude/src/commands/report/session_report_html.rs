use std::{fmt::Write as _, path::Path};

use ccusage_core::{Result, cli_error, format_currency, format_number};

use super::session_report::{
    ModelRow, RequestRanking, RequestRow, SessionReport, TokenBreakdown, format_permille,
    format_ratio,
};

const PALETTE_SIZE: usize = 6;

const STYLE: &str = "\
:root{color-scheme:light dark;--bg:#f6f7f9;--card:#fff;--text:#1d2530;--muted:#657084;--line:#e3e7ee;--track:#e9edf3;\
--c0:#4f7cff;--c1:#f08a3c;--c2:#2fb27c;--c3:#b25fd9;--c4:#e0b52c;--c5:#e5586e}\
@media(prefers-color-scheme:dark){:root{--bg:#12161c;--card:#1b212b;--text:#e6eaf0;--muted:#97a2b5;--line:#2b3340;--track:#2b3340}}\
*{box-sizing:border-box}\
body{margin:0;padding:32px 16px;background:var(--bg);color:var(--text);font:15px/1.5 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif}\
main{max-width:1040px;margin:0 auto}\
h1{margin:0;font-size:24px}\
h2{margin:0 0 12px;font-size:16px}\
.id{margin:4px 0 24px;color:var(--muted);font-family:ui-monospace,Menlo,Consolas,monospace;word-break:break-all}\
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:12px;margin-bottom:16px}\
.card,section{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:16px}\
section{margin-bottom:16px;overflow-x:auto}\
.label{color:var(--muted);font-size:12px;text-transform:uppercase;letter-spacing:.04em}\
.value{margin-top:4px;font-size:22px;font-weight:600;font-variant-numeric:tabular-nums}\
.split{display:flex;height:14px;border-radius:7px;overflow:hidden;background:var(--track);margin:0 0 16px}\
.split div{height:100%}\
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}\
th,td{padding:8px 10px;border-bottom:1px solid var(--line);text-align:right;white-space:nowrap}\
th{color:var(--muted);font-size:12px;font-weight:600;text-transform:uppercase;letter-spacing:.04em}\
th:first-child,td:first-child,.left{text-align:left}\
tbody tr:last-child td,tfoot td{border-bottom:0}\
tfoot td{font-weight:600;border-top:2px solid var(--line)}\
.model{display:inline-flex;align-items:center;gap:8px;font-family:ui-monospace,Menlo,Consolas,monospace}\
.dot{width:10px;height:10px;border-radius:50%;flex:none}\
.share{display:flex;align-items:center;gap:8px;justify-content:flex-end}\
.bar{width:120px;height:10px;border-radius:5px;background:var(--track);overflow:hidden}\
.bar div{height:100%}\
.note{margin:12px 0 0;color:var(--muted);font-size:13px}\
.c0{background:var(--c0)}.c1{background:var(--c1)}.c2{background:var(--c2)}.c3{background:var(--c3)}.c4{background:var(--c4)}.c5{background:var(--c5)}";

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

fn palette_class(index: usize) -> String {
    format!("c{}", index % PALETTE_SIZE)
}

fn card(label: &str, value: &str) -> String {
    format!(
        "<div class=\"card\"><div class=\"label\">{label}</div><div class=\"value\">{}</div></div>",
        escape_html(value)
    )
}

fn model_cells(tokens: &TokenBreakdown) -> String {
    format!(
        "<td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
        format_number(tokens.input),
        format_number(tokens.output),
        format_number(tokens.cache_creation),
        format_number(tokens.cache_read),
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

fn model_row(row: &ModelRow, index: usize, with_cost: bool) -> String {
    let mut html = format!(
        "<tr><td><span class=\"model\"><span class=\"dot {}\"></span>{}</span></td>{}",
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
    let mut html = String::from("<section><h2>Models</h2>");
    if with_cost {
        html.push_str("<div class=\"split\">");
        for (index, row) in report.models.iter().enumerate() {
            let _ = write!(
                html,
                "<div class=\"{}\" style=\"width:{}\" title=\"{}\"></div>",
                palette_class(index),
                format_permille(row.cost_share_permille),
                escape_html(&row.model),
            );
        }
        html.push_str("</div>");
    }
    html.push_str(
        "<table><thead><tr><th>Model</th><th>Input</th><th>Output</th><th>Cache create</th><th>Cache read</th><th>Cache read %</th>",
    );
    if with_cost {
        html.push_str("<th>Cost (USD)</th><th>Cost share</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for (index, row) in report.models.iter().enumerate() {
        html.push_str(&model_row(row, index, with_cost));
    }
    html.push_str("</tbody><tfoot><tr><td>Total</td>");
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

fn request_row(rank: usize, request: &RequestRow, with_cost: bool) -> String {
    let mut html = format!(
        "<tr><td>{rank}</td><td class=\"left\">{}</td><td class=\"left\"><span class=\"model\">{}</span></td><td>{}</td>",
        escape_html(&request.timestamp),
        escape_html(&request.model),
        format_number(request.tokens.total),
    );
    if with_cost {
        let _ = write!(html, "<td>{}</td>", format_currency(request.cost));
    }
    html.push_str("</tr>");
    html
}

fn requests_section(report: &SessionReport, with_cost: bool) -> String {
    if report.top_requests.is_empty() {
        return String::new();
    }
    let title = match report.ranking {
        RequestRanking::Cost => "Most expensive requests (top 5)",
        RequestRanking::Tokens => "Largest requests by total tokens (top 5)",
    };
    let mut html = format!(
        "<section><h2>{title}</h2><table><thead><tr><th>Rank</th><th class=\"left\">Time</th><th class=\"left\">Model</th><th>Total tokens</th>"
    );
    if with_cost {
        html.push_str("<th>Cost (USD)</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for (index, request) in report.top_requests.iter().enumerate() {
        html.push_str(&request_row(index + 1, request, with_cost));
    }
    html.push_str("</tbody></table></section>");
    html
}

pub(super) fn render_session_report_html(report: &SessionReport, with_cost: bool) -> String {
    let session_id = escape_html(&report.session_id);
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
<title>Claude Code Session Report - {session_id}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n\
<h1>Claude Code Session Report</h1>\n<p class=\"id\">{session_id}</p>\n\
<div class=\"cards\">{cards}</div>\n{}\n{}\n</main>\n</body>\n</html>\n",
        models_section(report, with_cost),
        requests_section(report, with_cost),
    )
}

pub(super) fn write_session_report_html(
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
    use super::super::session_report::SessionTotals;
    use super::*;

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
            session_id: "session-a".to_string(),
            totals: SessionTotals {
                tokens: tokens(100, 20, 0, 100),
                cost: 4.0,
                requests: 2,
            },
            models: vec![
                ModelRow {
                    model: model.to_string(),
                    tokens: tokens(60, 10, 0, 100),
                    cost: 3.0,
                    cost_share_permille: 750,
                },
                ModelRow {
                    model: "claude-sonnet-4".to_string(),
                    tokens: tokens(40, 10, 0, 0),
                    cost: 1.0,
                    cost_share_permille: 250,
                },
            ],
            ranking: RequestRanking::Cost,
            top_requests: vec![RequestRow {
                timestamp: "2026-09-15 12:00:00".to_string(),
                model: model.to_string(),
                tokens: tokens(60, 10, 0, 100),
                cost: 3.0,
            }],
        }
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
        hostile.session_id = "<img src=x onerror=alert(1)>".to_string();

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
    fn cache_read_ratio_is_shown_per_model_and_overall() {
        let html = render_session_report_html(&report("claude-opus-4"), true);

        assert!(html.contains("<td>62.5%</td>"));
        assert!(html.contains("Overall: 50.0%."));
    }

    #[test]
    fn without_cost_the_document_has_no_money_and_ranks_by_tokens() {
        let mut free = report("claude-opus-4");
        free.ranking = RequestRanking::Tokens;

        let html = render_session_report_html(&free, false);

        assert!(!html.contains('$'));
        assert!(!html.contains("Cost"));
        assert!(!html.contains("class=\"bar\""));
        assert!(html.contains("Largest requests by total tokens (top 5)"));
    }
}
