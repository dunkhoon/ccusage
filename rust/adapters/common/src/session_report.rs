use std::collections::BTreeSet;

use ccusage_core::{
    Color, ColumnKind, LoadedEntry, ModelBreakdown, Result, SimpleTable, TimestampMs, TokenCounts,
    UsageSummary, cli::SharedArgs, color, format_currency, format_number, format_rfc3339_millis,
    model_aliases, print_box_title, print_estimated_pricing_notes_for_models,
    print_missing_pricing_warnings_for_models, sanitize_terminal_text, short_model_name,
    terminal_style, terminal_width,
};
use jiff::tz::TimeZone;

use crate::workspace::WorkspaceRoot;

pub mod html;

const TOP_REQUEST_LIMIT: usize = 5;
const SHARE_BAR_WIDTH: u32 = 10;
const COMPACT_WIDTH_THRESHOLD: usize = 140;
const PERMILLE: u32 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct TokenBreakdown {
    pub(super) input: u64,
    pub(super) output: u64,
    pub(super) cache_creation: u64,
    pub(super) cache_read: u64,
    pub(super) total: u64,
}

impl TokenBreakdown {
    pub(super) fn cache_read_ratio(&self) -> Option<f64> {
        let denominator = self
            .input
            .saturating_add(self.cache_creation)
            .saturating_add(self.cache_read);
        (denominator > 0).then_some(self.cache_read as f64 / denominator as f64)
    }

    fn saturating_add(self, other: Self) -> Self {
        Self {
            input: self.input.saturating_add(other.input),
            output: self.output.saturating_add(other.output),
            cache_creation: self.cache_creation.saturating_add(other.cache_creation),
            cache_read: self.cache_read.saturating_add(other.cache_read),
            total: self.total.saturating_add(other.total),
        }
    }

    fn of_model(model: &ModelBreakdown) -> Self {
        Self {
            input: model.input_tokens,
            output: model.output_tokens,
            cache_creation: model.cache_creation_tokens,
            cache_read: model.cache_read_tokens,
            total: model.total_tokens(),
        }
    }

    fn of_summary(summary: &UsageSummary) -> Self {
        Self {
            input: summary.input_tokens,
            output: summary.output_tokens,
            cache_creation: summary.cache_creation_tokens,
            cache_read: summary.cache_read_tokens,
            total: summary.total_tokens(),
        }
    }

    fn of_entry(entry: &LoadedEntry) -> Self {
        let mut counts = TokenCounts::default();
        counts.add_usage(entry.usage);
        Self {
            input: counts.input_tokens,
            output: counts.output_tokens,
            cache_creation: counts.cache_creation_tokens,
            cache_read: counts.cache_read_tokens,
            total: counts.total().saturating_add(entry.extra_total_tokens),
        }
    }
}

pub(super) struct ModelRow {
    pub(super) agent: &'static str,
    pub(super) model: String,
    pub(super) tokens: TokenBreakdown,
    pub(super) cost: f64,
    pub(super) cost_share_permille: u32,
}

pub(super) struct RequestRow {
    pub(super) agent: &'static str,
    pub(super) timestamp: String,
    pub(super) model: String,
    pub(super) tokens: TokenBreakdown,
    pub(super) cost: f64,
}

pub(super) struct SessionTotals {
    pub(super) tokens: TokenBreakdown,
    pub(super) cost: f64,
    pub(super) requests: usize,
}

pub enum ReportScope {
    Session { id: String, title: Option<String> },
    Workspace { root: WorkspaceRoot },
}

impl ReportScope {
    pub(super) fn heading(&self) -> &'static str {
        match self {
            Self::Session { .. } => "Claude Code Session Report",
            Self::Workspace { .. } => "Workspace Usage Report",
        }
    }

    pub(super) fn subject(&self) -> String {
        match self {
            Self::Session { id, .. } => id.clone(),
            Self::Workspace { root } => root.to_string(),
        }
    }

    pub(super) fn name(&self) -> Option<&str> {
        match self {
            Self::Session { title, .. } => title.as_deref(),
            Self::Workspace { .. } => None,
        }
    }

    fn total_label(&self) -> &'static str {
        match self {
            Self::Session { .. } => "Session total",
            Self::Workspace { .. } => "Workspace total",
        }
    }

    pub(super) fn shows_agent(&self) -> bool {
        matches!(self, Self::Workspace { .. })
    }
}

/// One agent's part of a report. Token and cost totals come from `summary`, and the request
/// count and top requests come from `entries`, so both must cover the same requests.
pub struct AgentUsage<'a> {
    pub agent: &'static str,
    pub summary: &'a UsageSummary,
    pub entries: Vec<&'a LoadedEntry>,
}

pub struct SessionReport {
    pub(super) scope: ReportScope,
    pub(super) totals: SessionTotals,
    pub(super) models: Vec<ModelRow>,
    pub(super) top_requests: Vec<RequestRow>,
    pub(super) unpriced_models: BTreeSet<String>,
    pub(super) estimated_models: BTreeSet<String>,
}

impl SessionReport {
    pub fn build(
        scope: ReportScope,
        usage: &[AgentUsage<'_>],
        include_requests: bool,
        timezone: &TimeZone,
    ) -> Self {
        let breakdowns = || {
            usage.iter().flat_map(|agent| {
                agent
                    .summary
                    .model_breakdowns
                    .iter()
                    .map(move |model| (agent.agent, model))
            })
        };
        let total_cost = usage
            .iter()
            .map(|agent| agent.summary.total_cost)
            .sum::<f64>();
        let costs = breakdowns()
            .map(|(_, model)| model.cost)
            .collect::<Vec<_>>();
        let shares = apportion_permille(&costs, total_cost);
        let models = breakdowns()
            .zip(shares)
            .map(|((agent, model), cost_share_permille)| ModelRow {
                agent,
                model: model.model_name.clone(),
                tokens: TokenBreakdown::of_model(model),
                cost: model.cost,
                cost_share_permille,
            })
            .collect();
        let models_where = |flagged: fn(&ModelBreakdown) -> bool| {
            breakdowns()
                .filter(|(_, model)| flagged(model))
                .map(|(_, model)| model.model_name.clone())
                .collect::<BTreeSet<_>>()
        };

        let mut ranked = if include_requests {
            usage
                .iter()
                .flat_map(|agent| agent.entries.iter().map(move |entry| (agent.agent, *entry)))
                .collect()
        } else {
            Vec::new()
        };
        ranked.sort_by(|(_, left), (_, right)| {
            right
                .cost
                .total_cmp(&left.cost)
                .then(left.timestamp.cmp(&right.timestamp))
        });
        let top_requests = ranked
            .into_iter()
            .take(TOP_REQUEST_LIMIT)
            .map(|(agent, entry)| RequestRow {
                agent,
                timestamp: format_request_time(entry.timestamp, timezone),
                model: entry.model.as_deref().map_or_else(
                    || "unknown".to_string(),
                    |model| model_aliases::resolve_model_name(model).into_owned(),
                ),
                tokens: TokenBreakdown::of_entry(entry),
                cost: entry.cost,
            })
            .collect();

        Self {
            scope,
            totals: SessionTotals {
                tokens: usage
                    .iter()
                    .map(|agent| TokenBreakdown::of_summary(agent.summary))
                    .fold(TokenBreakdown::default(), TokenBreakdown::saturating_add),
                cost: total_cost,
                requests: usage.iter().map(|agent| agent.entries.len()).sum(),
            },
            models,
            top_requests,
            unpriced_models: models_where(|model| model.missing_pricing),
            estimated_models: models_where(|model| model.estimated_pricing),
        }
    }
}

fn format_request_time(timestamp: TimestampMs, timezone: &TimeZone) -> String {
    jiff::Timestamp::from_millisecond(timestamp.as_millis()).map_or_else(
        |_| format_rfc3339_millis(timestamp),
        |instant| {
            timezone
                .to_datetime(instant)
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

// NOTE(2026-12-07): Largest-remainder rounding keeps the shown shares at 100.0%. Plain rounding shows three equal shares as 99.9% in total.
fn apportion_permille(weights: &[f64], total: f64) -> Vec<u32> {
    if total <= 0.0 {
        return vec![0; weights.len()];
    }
    let exact = weights
        .iter()
        .map(|weight| weight / total * f64::from(PERMILLE))
        .collect::<Vec<_>>();
    let target = exact.iter().sum::<f64>().round() as u32;
    let mut shares = exact
        .iter()
        .map(|value| value.floor() as u32)
        .collect::<Vec<_>>();
    let mut order = (0..exact.len()).collect::<Vec<_>>();
    order.sort_by(|&left, &right| {
        let remainder = |index: usize| exact[index] - exact[index].floor();
        remainder(right).total_cmp(&remainder(left))
    });
    let leftover = target.saturating_sub(shares.iter().sum::<u32>()) as usize;
    for index in order.into_iter().take(leftover) {
        shares[index] += 1;
    }
    shares
}

pub(super) fn format_permille(permille: u32) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

fn model_label(model: &str, compact: bool) -> String {
    if compact {
        sanitize_terminal_text(&short_model_name(model))
    } else {
        sanitize_terminal_text(model)
    }
}

pub(super) fn format_ratio(ratio: Option<f64>) -> String {
    ratio.map_or_else(|| "-".to_string(), |ratio| format!("{:.1}%", ratio * 100.0))
}

fn share_bar(shared: &SharedArgs, permille: u32) -> String {
    let filled = ((permille * SHARE_BAR_WIDTH + PERMILLE / 2) / PERMILLE).min(SHARE_BAR_WIDTH);
    format!(
        "{}{} {}",
        color(shared, "\u{2588}".repeat(filled as usize), Color::Green),
        color(
            shared,
            "\u{2591}".repeat((SHARE_BAR_WIDTH - filled) as usize),
            Color::Grey
        ),
        format_permille(permille)
    )
}

pub fn print_session_report(report: &SessionReport, shared: &SharedArgs) -> Result<()> {
    print_box_title(
        &format!(
            "{} - {}",
            report.scope.heading(),
            sanitize_terminal_text(&report.scope.subject())
        ),
        shared,
    )?;
    if let Some(name) = report.scope.name() {
        ccusage_core::outln!("Session name: {}\n", sanitize_terminal_text(name))?;
    }
    let compact = shared.compact || terminal_width() < COMPACT_WIDTH_THRESHOLD;
    print_model_table(report, shared, compact)?;
    ccusage_core::outln!(
        "\nCache read ratio: {} overall (read / (input + create + read))",
        format_ratio(report.totals.tokens.cache_read_ratio())
    )?;
    let cost = if shared.no_cost {
        String::new()
    } else {
        format!(", {}", format_currency(report.totals.cost))
    };
    ccusage_core::outln!(
        "{}: {} tokens{cost}, {} requests",
        report.scope.total_label(),
        format_number(report.totals.tokens.total),
        format_number(report.totals.requests as u64)
    )?;
    print_request_table(report, shared, compact)?;

    print_estimated_pricing_notes_for_models(report.estimated_models.iter().map(String::as_str));
    print_missing_pricing_warnings_for_models(
        report.unpriced_models.iter().map(String::as_str),
        shared.offline,
    );
    Ok(())
}

fn print_model_table(report: &SessionReport, shared: &SharedArgs, compact: bool) -> Result<()> {
    let shows_agent = report.scope.shows_agent();
    let mut headers = Vec::new();
    let mut kinds = Vec::new();
    if shows_agent {
        headers.push("Agent");
        kinds.push(ColumnKind::Text);
    }
    headers.push("Model");
    kinds.push(ColumnKind::Models);
    if compact {
        headers.extend(["Total Tokens", "Cache Read %"]);
        kinds.extend([ColumnKind::Numeric, ColumnKind::Numeric]);
    } else {
        headers.extend([
            "Input",
            "Output",
            "Cache Create",
            "Cache Read",
            "Total Tokens",
            "Cache Read %",
        ]);
        kinds.extend([ColumnKind::Numeric; 6]);
    }
    if !shared.no_cost {
        headers.extend(["Cost (USD)", "Cost Share"]);
        kinds.extend([ColumnKind::Numeric, ColumnKind::Numeric]);
    }
    let mut table = SimpleTable::new(headers, kinds, terminal_style(shared))
        .with_terminal_width(terminal_width());

    let token_cells = |tokens: &TokenBreakdown| -> Vec<String> {
        if compact {
            vec![
                format_number(tokens.total),
                format_ratio(tokens.cache_read_ratio()),
            ]
        } else {
            vec![
                format_number(tokens.input),
                format_number(tokens.output),
                format_number(tokens.cache_creation),
                format_number(tokens.cache_read),
                format_number(tokens.total),
                format_ratio(tokens.cache_read_ratio()),
            ]
        }
    };
    for row in &report.models {
        let mut cells = Vec::new();
        if shows_agent {
            cells.push(row.agent.to_string());
        }
        cells.push(model_label(&row.model, compact));
        cells.extend(token_cells(&row.tokens));
        if !shared.no_cost {
            cells.push(format_currency(row.cost));
            cells.push(share_bar(shared, row.cost_share_permille));
        }
        table.push(cells);
    }

    table.separator();
    let total = |value: String| color(shared, value, Color::Yellow);
    let mut cells = vec![total("Total".to_string())];
    if shows_agent {
        cells.push(String::new());
    }
    cells.extend(token_cells(&report.totals.tokens).into_iter().map(total));
    if !shared.no_cost {
        cells.push(total(format_currency(report.totals.cost)));
        let share = report
            .models
            .iter()
            .map(|row| row.cost_share_permille)
            .sum::<u32>();
        cells.push(total(format_permille(share)));
    }
    table.push(cells);
    table.print()?;
    Ok(())
}

fn print_request_table(report: &SessionReport, shared: &SharedArgs, compact: bool) -> Result<()> {
    if report.top_requests.is_empty() {
        return Ok(());
    }
    ccusage_core::outln!("\nMost expensive requests (top {TOP_REQUEST_LIMIT})")?;
    let shows_agent = report.scope.shows_agent();
    let mut headers = vec!["Rank", "Time"];
    let mut kinds = vec![ColumnKind::Primary, ColumnKind::Text];
    if shows_agent {
        headers.push("Agent");
        kinds.push(ColumnKind::Text);
    }
    headers.extend(["Model", "Total Tokens", "Cost (USD)"]);
    kinds.extend([ColumnKind::Models, ColumnKind::Numeric, ColumnKind::Numeric]);
    let mut table = SimpleTable::new(headers, kinds, terminal_style(shared))
        .with_terminal_width(terminal_width());
    for (index, request) in report.top_requests.iter().enumerate() {
        let mut cells = vec![(index + 1).to_string(), request.timestamp.clone()];
        if shows_agent {
            cells.push(request.agent.to_string());
        }
        cells.extend([
            model_label(&request.model, compact),
            format_number(request.tokens.total),
            format_currency(request.cost),
        ]);
        table.push(cells);
    }
    table.print()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ccusage_core::SessionAccumulator;

    use super::*;

    fn priced(model: &str, cost: f64, timestamp: &str) -> LoadedEntry {
        LoadedEntry {
            cost,
            model: Some(model.to_string()),
            ..crate::test_source::entry("session", timestamp, 10)
        }
    }

    fn summary(entries: &[LoadedEntry]) -> UsageSummary {
        let mut session = SessionAccumulator::default();
        for entry in entries {
            session.add_entry(entry);
        }
        session.into_summary().unwrap()
    }

    #[test]
    fn workspace_rows_follow_agent_order_and_share_one_total() {
        let claude = [
            priced("claude-opus-5", 1.0, "2026-01-01T10:00:00.000Z"),
            priced("claude-sonnet-4", 3.0, "2026-01-01T11:00:00.000Z"),
        ];
        let codex = [priced("gpt-5", 4.0, "2026-01-01T12:00:00.000Z")];
        let (claude_summary, codex_summary) = (summary(&claude), summary(&codex));
        let usage = [
            AgentUsage {
                agent: "Claude",
                summary: &claude_summary,
                entries: claude.iter().collect(),
            },
            AgentUsage {
                agent: "Codex",
                summary: &codex_summary,
                entries: codex.iter().collect(),
            },
        ];
        let scope = ReportScope::Workspace {
            root: WorkspaceRoot::parse(Path::new("workspace")).unwrap(),
        };

        let report = SessionReport::build(scope, &usage, true, &TimeZone::UTC);

        let models = report
            .models
            .iter()
            .map(|row| (row.agent, row.model.as_str(), row.cost_share_permille))
            .collect::<Vec<_>>();
        assert_eq!(
            models,
            [
                ("Claude", "claude-sonnet-4", 375),
                ("Claude", "claude-opus-5", 125),
                ("Codex", "gpt-5", 500),
            ]
        );
        let ranked = report
            .top_requests
            .iter()
            .map(|row| (row.agent, row.cost))
            .collect::<Vec<_>>();
        assert_eq!(ranked, [("Codex", 4.0), ("Claude", 3.0), ("Claude", 1.0)]);
        assert_eq!(report.totals.cost, 8.0);
        assert_eq!(report.totals.requests, 3);
        assert_eq!(report.totals.tokens.input, 30);
    }

    #[test]
    fn shares_that_round_down_still_add_up_to_one_hundred_percent() {
        let shares = apportion_permille(&[1.0, 1.0, 1.0], 3.0);

        assert_eq!(shares.iter().sum::<u32>(), 1000);
        assert_eq!(shares, [334, 333, 333]);
    }

    #[test]
    fn shares_of_an_unpriced_session_are_zero() {
        assert_eq!(apportion_permille(&[0.0, 0.0], 0.0), [0, 0]);
    }

    #[test]
    fn shares_leave_out_cost_that_no_listed_model_owns() {
        let shares = apportion_permille(&[1.0, 1.0], 4.0);

        assert_eq!(shares, [250, 250]);
    }

    #[test]
    fn cache_read_ratio_divides_by_every_input_side_token() {
        let tokens = TokenBreakdown {
            input: 10,
            output: 99,
            cache_creation: 30,
            cache_read: 60,
            total: 199,
        };

        assert_eq!(tokens.cache_read_ratio(), Some(0.6));
        assert_eq!(TokenBreakdown::default().cache_read_ratio(), None);
    }
}
