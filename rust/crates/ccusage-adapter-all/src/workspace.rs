use ccusage_adapter_common::{
    filter_loaded_entries_by_date,
    session_report::{
        AgentUsage, ReportScope, SessionReport, html::write_session_report_html,
        print_session_report,
    },
    source::{LoadKind, LoadRequest, ProgressOwner, SourceOptions, UsageSource},
    workspace::WorkspaceRoot,
};
use ccusage_core::{SessionAccumulator, resolve_tz};

use crate::{
    LoadedEntry, Result,
    adapter::{claude, opencode},
    cli::{SharedArgs, WorkspaceReportArgs},
    loader::retain_claude_uncounted,
    sources::SOURCES,
};

pub fn run_workspace_report(args: WorkspaceReportArgs) -> Result<()> {
    let root = WorkspaceRoot::parse(&args.root)?;
    let shared = &args.unified.shared;
    let loaded = load_workspace_entries(&args, &root)?;
    if loaded.is_empty() {
        ccusage_core::errln!("No usage found under {root}");
        return Ok(());
    }

    let mut summaries = Vec::with_capacity(loaded.len());
    for (_, entries) in &loaded {
        let mut session = SessionAccumulator::default();
        for entry in entries {
            session.add_entry(entry);
        }
        summaries.push(session.into_summary()?);
    }
    let usage = loaded
        .iter()
        .zip(&summaries)
        .map(|((agent, entries), summary)| AgentUsage {
            agent,
            summary,
            entries: entries.iter().collect(),
        })
        .collect::<Vec<_>>();

    let timezone = resolve_tz(shared.timezone.as_ref());
    let report = SessionReport::build(
        ReportScope::Workspace { root },
        &usage,
        !shared.no_cost,
        &timezone,
    );
    print_session_report(&report, shared)?;
    if let Some(path) = &args.report.html {
        write_session_report_html(&report, !shared.no_cost, path)?;
        ccusage_core::errln!("Wrote HTML report to {}", path.display());
    }
    Ok(())
}

fn load_workspace_entries(
    args: &WorkspaceReportArgs,
    root: &WorkspaceRoot,
) -> Result<Vec<(&'static str, Vec<LoadedEntry>)>> {
    let source_shared = |id| {
        args.unified
            .sources
            .get(id)
            .map_or(&args.unified.shared, |source| &source.shared)
    };
    let mut loaded = Vec::new();
    for source in SOURCES {
        let shared = source_shared(source.id());
        let request = LoadRequest {
            kind: LoadKind::Session,
            shared,
            options: SourceOptions::from_source(args.unified.sources.get(source.id())),
            pricing: None,
            progress: ProgressOwner::Source,
        };
        let mut entries = if source.id() == opencode::SOURCE.id() {
            opencode_workspace_entries(&request, root, source_shared(claude::SOURCE.id()))?
        } else {
            let Some(entries) = source.workspace_entries(&request, root) else {
                continue;
            };
            entries?
        };
        filter_loaded_entries_by_date(&mut entries, shared);
        if !entries.is_empty() {
            loaded.push((source.label(), entries));
        }
    }
    Ok(loaded)
}

fn opencode_workspace_entries(
    request: &LoadRequest<'_>,
    root: &WorkspaceRoot,
    claude_shared: &SharedArgs,
) -> Result<Vec<LoadedEntry>> {
    let linked = opencode::SOURCE.workspace_entries_with_native_sessions(request, root)?;
    let (entries, claude_diagnostics) = retain_claude_uncounted(linked, claude_shared)?;
    if let Some(diagnostics) = claude_diagnostics {
        diagnostics.emit(claude_shared.debug);
    }
    Ok(entries)
}
