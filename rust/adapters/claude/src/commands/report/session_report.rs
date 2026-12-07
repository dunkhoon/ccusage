use ccusage_core::{
    Color, ColumnKind, LoadedEntry, ModelBreakdown, Result, SimpleTable, TimestampMs, TokenCounts,
    Totals, UsageSummary, cli::SharedArgs, color, format_currency, format_number,
    format_rfc3339_millis, model_aliases, print_box_title,
    print_estimated_pricing_notes_for_models, print_missing_pricing_warnings_for_models,
    sanitize_terminal_text, short_model_name, terminal_style, terminal_width,
};
use jiff::tz::TimeZone;

const TOP_REQUEST_LIMIT: usize = 5;
const SHARE_BAR_WIDTH: u32 = 10;
const COMPACT_WIDTH_THRESHOLD: usize = 120;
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
    pub(super) model: String,
    pub(super) tokens: TokenBreakdown,
    pub(super) cost: f64,
    pub(super) cost_share_permille: u32,
}

pub(super) struct RequestRow {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RequestRanking {
    Cost,
    Tokens,
}

pub(super) struct SessionReport {
    pub(super) session_id: String,
    pub(super) totals: SessionTotals,
    pub(super) models: Vec<ModelRow>,
    pub(super) ranking: RequestRanking,
    pub(super) top_requests: Vec<RequestRow>,
}

impl SessionReport {
    pub(super) fn build(
        session_id: &str,
        summary: &UsageSummary,
        entries: &[&LoadedEntry],
        ranking: RequestRanking,
        timezone: &TimeZone,
    ) -> Self {
        let costs = summary
            .model_breakdowns
            .iter()
            .map(|model| model.cost)
            .collect::<Vec<_>>();
        let shares = apportion_permille(&costs, summary.total_cost);
        let models = summary
            .model_breakdowns
            .iter()
            .zip(shares)
            .map(|(model, cost_share_permille)| ModelRow {
                model: model.model_name.clone(),
                tokens: TokenBreakdown::of_model(model),
                cost: model.cost,
                cost_share_permille,
            })
            .collect();

        let mut ranked = entries.to_vec();
        ranked.sort_by(|left, right| {
            let by_ranking = match ranking {
                RequestRanking::Cost => right.cost.total_cmp(&left.cost),
                RequestRanking::Tokens => TokenBreakdown::of_entry(right)
                    .total
                    .cmp(&TokenBreakdown::of_entry(left).total),
            };
            by_ranking.then(left.timestamp.cmp(&right.timestamp))
        });
        let top_requests = ranked
            .into_iter()
            .take(TOP_REQUEST_LIMIT)
            .map(|entry| RequestRow {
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
            session_id: session_id.to_string(),
            totals: SessionTotals {
                tokens: TokenBreakdown::of_summary(summary),
                cost: summary.total_cost,
                requests: entries.len(),
            },
            models,
            ranking,
            top_requests,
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

fn format_permille(permille: u32) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

fn model_label(model: &str, compact: bool) -> String {
    if compact {
        sanitize_terminal_text(&short_model_name(model))
    } else {
        sanitize_terminal_text(model)
    }
}

fn format_ratio(ratio: Option<f64>) -> String {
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

pub(super) fn print_session_report(
    report: &SessionReport,
    summary: &UsageSummary,
    shared: &SharedArgs,
) -> Result<()> {
    print_box_title(
        &format!(
            "Claude Code Session Report - {}",
            sanitize_terminal_text(&report.session_id)
        ),
        shared,
    )?;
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
        "Session total: {} tokens{cost}, {} requests",
        format_number(report.totals.tokens.total),
        format_number(report.totals.requests as u64)
    )?;
    print_request_table(report, shared, compact)?;

    let totals = Totals::from_summaries(std::slice::from_ref(summary));
    print_estimated_pricing_notes_for_models(totals.estimated_models.iter().map(String::as_str));
    print_missing_pricing_warnings_for_models(
        totals.unpriced_models.iter().map(String::as_str),
        shared.offline,
    );
    Ok(())
}

fn print_model_table(report: &SessionReport, shared: &SharedArgs, compact: bool) -> Result<()> {
    let mut headers = vec!["Model"];
    let mut kinds = vec![ColumnKind::Models];
    if compact {
        headers.extend(["Total Tokens", "Cache Read %"]);
        kinds.extend([ColumnKind::Numeric, ColumnKind::Numeric]);
    } else {
        headers.extend([
            "Input",
            "Output",
            "Cache Create",
            "Cache Read",
            "Cache Read %",
        ]);
        kinds.extend([ColumnKind::Numeric; 5]);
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
                format_ratio(tokens.cache_read_ratio()),
            ]
        }
    };
    for row in &report.models {
        let mut cells = vec![model_label(&row.model, compact)];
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
    let title = match report.ranking {
        RequestRanking::Cost => "Most expensive requests",
        RequestRanking::Tokens => "Largest requests by total tokens",
    };
    ccusage_core::outln!("\n{title} (top {TOP_REQUEST_LIMIT})")?;
    let mut headers = vec!["Rank", "Time", "Model", "Total Tokens"];
    let mut kinds = vec![
        ColumnKind::Primary,
        ColumnKind::Text,
        ColumnKind::Models,
        ColumnKind::Numeric,
    ];
    if !shared.no_cost {
        headers.push("Cost (USD)");
        kinds.push(ColumnKind::Numeric);
    }
    let mut table = SimpleTable::new(headers, kinds, terminal_style(shared))
        .with_terminal_width(terminal_width());
    for (index, request) in report.top_requests.iter().enumerate() {
        let mut cells = vec![
            (index + 1).to_string(),
            request.timestamp.clone(),
            model_label(&request.model, compact),
            format_number(request.tokens.total),
        ];
        if !shared.no_cost {
            cells.push(format_currency(request.cost));
        }
        table.push(cells);
    }
    table.print()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
