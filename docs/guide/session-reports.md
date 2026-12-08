# Session Usage

Session usage shows usage grouped by individual conversations, threads, or sessions. `ccusage session` combines all detected supported sources; use `ccusage <source> session` to inspect one source's session format.

## Basic Usage

```bash
ccusage session
ccusage codex session
ccusage opencode session
ccusage amp session
ccusage pi session
ccusage qwen session
```

Use `ccusage claude session --project <name>` to list sessions from one Claude project. The same flag on `ccusage session` filters the Claude Code rows in the unified report.

## Specific Session Lookup

Query individual session details by providing a session ID:

```bash
ccusage claude session --id <session-id>
ccusage codex session --id <session-id>
```

Claude session lookups with `--id` search across projects even when a project filter is set.

This is particularly useful for:

- **Custom statuslines**: Integrate specific session data into your development environment
- **Programmatic usage**: Extract session metrics for scripts and automation
- **Detailed analysis**: Get comprehensive data about a single conversation

### Examples

```bash
# Get session data in table format
ccusage claude session --id session-abc123-def456

# Add per-model rows to the session table
ccusage claude session --id session-abc123-def456 --breakdown

# Get session data as JSON for scripting
ccusage codex session --id codex://threads/01a0bb8c-c7c0-7630-9d82-860b875930f0 --json

# Extract just the cost using jq
ccusage codex session --id 01a0bb8c-c7c0-7630-9d82-860b875930f0 --json | jq '.totalCost'

# Use in a custom statusline script
COST=$(ccusage claude session --id "$SESSION_ID" --json | jq '.totalCost')
echo "Current session: \$${COST}"
```

The table shows the same columns as `ccusage claude session`, restricted to that one session, and `--breakdown` adds a row per model. Claude's JSON output keeps `sessionId`, `totalCost`, `totalTokens`, and the per-request `entries`, and also carries the session's `modelsUsed` and per-model `modelBreakdowns`.

### Session ID Format

For Claude Code, session IDs are the actual filenames (without `.jsonl` extension) stored in Claude data directories. They typically look like:

- `session-20260516-abc123-def456`
- `project-conversation-xyz789`

You can find Claude session IDs by running `ccusage claude session` and looking for the files in your Claude data directory.

For Codex, use the `sessionId` from `ccusage codex session --json`. The lookup accepts that full ID, its JSONL filename with or without the `.jsonl` or `.jsonl.zst` extension, the trailing UUID, or a `codex://threads/<uuid>` URI. A shortened UUID is not accepted, and a UUID that matches more than one session is reported as ambiguous.

### Session Report

Add `--report` to a Claude session lookup to analyze where one session's usage and cost went. It works with `ccusage claude session --id` and with `ccusage session --id`, and both print the same report:

```bash
ccusage claude session --id session-abc123-def456 --report
ccusage session --id session-abc123-def456 --report
```

```text
╭────────────────────────────────────────────╮
│                                            │
│   Claude Code Session Report - session-a   │
│                                            │
╰────────────────────────────────────────────╯

┌──────────────────────────┬───────────┬───────────┬───────────────┬─────────────┬───────────────┬───────────────┬─────────────┬───────────────────┐
│ Model                    │     Input │    Output │  Cache Create │  Cache Read │  Total Tokens │  Cache Read % │  Cost (USD) │        Cost Share │
├──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ claude-opus-4-20250514   │       140 │        25 │           500 │       2,200 │         2,865 │         77.5% │       $6.75 │  ████████░░ 79.9% │
├──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ claude-sonnet-4-20250514 │        75 │        14 │           100 │         650 │           839 │         78.8% │       $1.70 │  ██░░░░░░░░ 20.1% │
├──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ Total                    │       215 │        39 │           600 │       2,850 │         3,704 │         77.8% │       $8.45 │            100.0% │
└──────────────────────────┴───────────┴───────────┴───────────────┴─────────────┴───────────────┴───────────────┴─────────────┴───────────────────┘

Cache read ratio: 77.8% overall (read / (input + create + read))
Session total: 3,704 tokens, $8.45, 7 requests

Most expensive requests (top 5)
┌──────────┬─────────────────────┬──────────────────────────┬───────────────┬─────────────┐
│ Rank     │ Time                │ Model                    │  Total Tokens │  Cost (USD) │
├──────────┼─────────────────────┼──────────────────────────┼───────────────┼─────────────┤
│ 1        │ 2026-09-15 12:05:00 │ claude-opus-4-20250514   │         1,572 │       $3.25 │
├──────────┼─────────────────────┼──────────────────────────┼───────────────┼─────────────┤
│ 2        │ 2026-09-15 12:03:00 │ claude-opus-4-20250514   │           959 │       $2.00 │
├──────────┼─────────────────────┼──────────────────────────┼───────────────┼─────────────┤
│ 3        │ 2026-09-15 12:01:00 │ claude-opus-4-20250514   │           334 │       $1.50 │
├──────────┼─────────────────────┼──────────────────────────┼───────────────┼─────────────┤
│ 4        │ 2026-09-15 12:02:00 │ claude-sonnet-4-20250514 │           548 │       $0.75 │
├──────────┼─────────────────────┼──────────────────────────┼───────────────┼─────────────┤
│ 5        │ 2026-09-15 12:06:00 │ claude-sonnet-4-20250514 │           223 │       $0.60 │
└──────────┴─────────────────────┴──────────────────────────┴───────────────┴─────────────┘
```

The report has three parts:

- **Models**: tokens, cost, and cost share for each model, with the session total below. Shares are rounded to a tenth of a percent and always add up to `100.0%`.
- **Cache read ratio**: `cache read / (input + cache create + cache read)`, per model in the table and for the whole session on its own line. It is `-` when a model has no input-side tokens.
- **Top 5 requests**: the five requests with the highest cost. Requests with equal cost are listed earliest first. Times use the `--timezone` zone, or the system zone without it.

When the session has a name, the report prints it as `Session name:` above the tables, and the HTML report shows it under the title. The name is the one you set with `/rename` in Claude Code, or else the one Claude Code generated, and a later name replaces an earlier one. A session without a name prints no such line.

`--no-cost` hides the cost and share columns and the table of most expensive requests, because that ranking is by cost. Terminals narrower than 140 columns, and `--compact`, get a layout with short model names and a single token column. `--breakdown` is accepted and has no further effect, because the report already lists every model. `--report` needs `--id`, or `--workspace` on `ccusage session`, and cannot be combined with `--json` or `--jq`; use the JSON output for scripting. An unknown ID prints `No session found with ID` and exits with code 0, as it does without `--report`.

### HTML Report

Add `--html <path>` to write the same report to a self-contained HTML file. The report is still printed to the terminal, and `Wrote HTML report to <path>` goes to stderr:

```bash
ccusage claude session --id session-abc123-def456 --html session-report.html
ccusage session --id session-abc123-def456 --report --html session-report.html
```

`--html` implies `--report`, so the two commands above are equivalent.

![HTML session report with a cost summary, a model table with cost share bars, and the five most expensive requests](/session-report-html.png)

The file has a model table with a bar for each cost share, the cache read ratio, and the top 5 requests. It uses inline CSS only. It has no scripts and makes no network requests, so you can open it from disk or send it as a single file. Model names, the session ID, and the path are escaped, so a model named `<script>x</script>` shows as plain text.

`--no-cost` removes every cost and share figure from the file as well. ccusage replaces an existing file at `<path>` without asking, and does not create missing folders. If the write fails, for example because the folder does not exist, ccusage prints the report, then exits with code 1 and an error that names the path. An unknown session ID writes no file.

### Workspace Report

Add `--workspace <path>` to `ccusage session` to report every request recorded in that folder or below it, across all sessions, in one report. Use it when one session hands work to subagents that run in the same project folder:

```bash
ccusage session --workspace "D:\Work\TR" --report
ccusage session --workspace . --html workspace-report.html
```

```text
╭────────────────────────────────────────────╮
│                                            │
│    Workspace Usage Report - D:\Work\TR     │
│                                            │
╰────────────────────────────────────────────╯

┌──────────┬──────────────────────────┬───────────┬───────────┬───────────────┬─────────────┬───────────────┬───────────────┬─────────────┬───────────────────┐
│ Agent    │ Model                    │     Input │    Output │  Cache Create │  Cache Read │  Total Tokens │  Cache Read % │  Cost (USD) │        Cost Share │
├──────────┼──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ Claude   │ claude-opus-4-20250514   │       110 │        21 │           300 │       2,100 │         2,531 │         83.7% │       $5.25 │  ████████░░ 76.6% │
├──────────┼──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ Claude   │ claude-sonnet-4-20250514 │        70 │        13 │           100 │         600 │           783 │         77.9% │       $1.60 │  ██░░░░░░░░ 23.4% │
├──────────┼──────────────────────────┼───────────┼───────────┼───────────────┼─────────────┼───────────────┼───────────────┼─────────────┼───────────────────┤
│ Total    │                          │       180 │        34 │           400 │       2,700 │         3,314 │         82.3% │       $6.85 │            100.0% │
└──────────┴──────────────────────────┴───────────┴───────────┴───────────────┴─────────────┴───────────────┴───────────────┴─────────────┴───────────────────┘

Cache read ratio: 82.3% overall (read / (input + create + read))
Workspace total: 3,314 tokens, $6.85, 5 requests

Most expensive requests (top 5)
┌──────────┬─────────────────────┬──────────┬──────────────────────────┬───────────────┬─────────────┐
│ Rank     │ Time                │ Agent    │ Model                    │  Total Tokens │  Cost (USD) │
├──────────┼─────────────────────┼──────────┼──────────────────────────┼───────────────┼─────────────┤
│ 1        │ 2026-09-15 12:00:00 │ Claude   │ claude-opus-4-20250514   │         1,572 │       $3.25 │
├──────────┼─────────────────────┼──────────┼──────────────────────────┼───────────────┼─────────────┤
│ 2        │ 2026-09-15 14:00:00 │ Claude   │ claude-opus-4-20250514   │           959 │       $2.00 │
├──────────┼─────────────────────┼──────────┼──────────────────────────┼───────────────┼─────────────┤
│ 3        │ 2026-09-15 12:05:00 │ Claude   │ claude-sonnet-4-20250514 │           548 │       $0.75 │
├──────────┼─────────────────────┼──────────┼──────────────────────────┼───────────────┼─────────────┤
│ 4        │ 2026-09-15 12:02:00 │ Claude   │ claude-sonnet-4-20250514 │           223 │       $0.60 │
├──────────┼─────────────────────┼──────────┼──────────────────────────┼───────────────┼─────────────┤
│ 5        │ 2026-09-15 14:03:00 │ Claude   │ claude-sonnet-4-20250514 │            12 │       $0.25 │
└──────────┴─────────────────────┴──────────┴──────────────────────────┴───────────────┴─────────────┘
```

The layout is the session report's, with four changes. The model table and the top 5 table start with an Agent column, the model table's `Total` label moves into that column, the total line reads `Workspace total:`, and there is no session name line. Model rows are grouped by agent, and the shares are taken from the cost of the whole workspace. The HTML report follows the same rules.

**Which folders match.** ccusage compares folder paths as text. A relative root such as `.` is made absolute against the current folder, and `.` and `..` in the root are resolved as text, so `../app` names the `app` folder next to the current one. `\` and `/` count as the same separator, trailing separators are ignored, and letter case is ignored on Windows only. A folder matches when it equals the root or continues it after a separator, so `D:\Work\TR\Client` is inside `D:\Work\TR` and `D:\Work\TR2` is not. ccusage does not read the file system or resolve symlinks, so a root reached through a symlink or a junction matches only the folders recorded under that same spelling. A request recorded in more than one transcript, as after a resumed session, counts once, as in every other report, and matches by the folder of the copy that ccusage keeps.

**Which agents are included.** The report includes Claude Code, Codex, and OpenCode. Other agents are left out. Claude Code writes the working folder (`cwd`) on every transcript line, so ccusage matches each request on its own. A session that moves between folders adds only its requests made under the root, and a subagent transcript counts when its lines record a folder under the root. A line without `cwd` never matches. Codex records the folder once, on the first line of a rollout, so ccusage matches the whole rollout on that folder. A forked rollout counts only its own requests, not the ones it copied from its parent, and a rollout whose first line records no folder never matches. A folder recorded in MSYS form such as `/d/Work/TR` does not match the root `D:\Work\TR`.

**How OpenCode rows are counted.** OpenCode records one folder for each session, so ccusage matches an OpenCode session by that folder, and every request of a matched session counts. A subagent session counts when its own recorded folder is under the root. A turn of the `claude-agent` provider is also saved in Claude Code's logs, so the report follows the rule in [Claude Agent Provider](/guide/opencode/#claude-agent-provider). When Claude Code counted the turn, the OpenCode row leaves it out, and the Claude row counts it only if its transcript line records a folder under the root. When Claude Code did not count it, for example because Claude Code has deleted the old transcript, the OpenCode row keeps it. OpenCode data that records no session folder, such as legacy `storage/message` files or a database whose `session` table has no `directory` column, cannot be matched to the root, so ccusage skips it and prints a note on stderr. Total Tokens and the `Workspace total:` line include tokens that the four token columns leave out, such as OpenCode reasoning tokens, as [Cache Tokens](/guide/getting-started#cache-tokens) explains.

`--workspace` needs `--report` or `--html`, and it exists only on `ccusage session`. It cannot be combined with `--id`, `--json`, `--jq`, `--sections`, or `--by-agent`. Each of these combinations exits with code 2 and its own message. `--since`, `--until`, `--timezone`, `--mode`, `--no-cost`, `--compact`, and `--project` work as they do in the session report, and `--since` and `--until` cut individual requests, not whole sessions. A model without a price, such as a self-hosted model, shows `$0.00` and is named in the missing-pricing warning, so compare such models by tokens. When no request matches, ccusage prints `No usage found under <root>` on stderr, writes no HTML file, and exits with code 0.

## Example Output

`ccusage session` lists the most expensive session first. This excerpt from the fixture report keeps that first row and the Total row; the other sessions are omitted:

```text
┌──────────┬────────────────────┬───────────────────────────┬────────────┬───────────┬───────────────┬─────────────┬───────────────┬─────────────┐
│ Session  │ Agent              │ Models                    │      Input │    Output │  Cache Create │  Cache Read │  Total Tokens │  Cost (USD) │
├──────────┼────────────────────┼───────────────────────────┼────────────┼───────────┼───────────────┼─────────────┼───────────────┼─────────────┤
│ sess-be… │ pi-agent           │ - [pi] claude-haiku-4-5   │      5,055 │     2,126 │           400 │      18,000 │        25,831 │       $4.02 │
│          │                    │ - [pi] claude-opus-4      │            │           │               │             │               │             │
│          │                    │ - [pi] claude-sonnet-4    │            │           │               │             │               │             │
│          │                    │ - [pi] gpt-5              │            │           │               │             │               │             │
├──────────┼────────────────────┼───────────────────────────┼────────────┼───────────┼───────────────┼─────────────┼───────────────┼─────────────┤
│ Total    │                    │                           │  1,348,649 │    58,942 │        17,865 │   1,311,467 │     2,740,360 │      $28.93 │
└──────────┴────────────────────┴───────────────────────────┴────────────┴───────────┴───────────────┴─────────────┴───────────────┴─────────────┘
```

The unified table has an Agent column and no Last Activity column; its JSON keeps the timestamp in `metadata.lastActivity`. Focused Claude tables include Last Activity.

## Understanding Session Data

### Session Metrics

- **Session**: The session ID. When the table is wider than the terminal, long IDs are shortened with `…`, as `sess-be…` is above; the unified table is often shortened because some sources use long IDs. The full ID is `period` in `ccusage session --json`, or `sessionId` in a focused report's JSON such as `ccusage claude session --json`
- **Input/Output Tokens**: Total tokens exchanged in the conversation
- **Cache Tokens**: Cache creation and read tokens for context efficiency
- **Cost**: Estimated USD cost for the usage shown; without a date filter, the entire conversation
- **Last Activity**: Date of the most recent message included in the report, shown in the report timezone (`--timezone`); JSON output keeps the full RFC 3339 [`lastActivity`](/guide/json-output#session-reports) timestamp

### Sorting

Every session report, unified (`ccusage session`) or per agent (`ccusage claude session`, `ccusage codex session`, and so on), lists the most expensive session first by default. Use `--order asc` for lowest cost first or `--order desc` for highest cost first. Equal costs sort by session ID in ascending order, whatever the order option; the unified report then breaks remaining ties by agent.

The `order` configuration option also controls this direction; an explicit CLI flag takes precedence. With mixed `--sections` reports, the selected order applies to session costs and chronological periods. Without an order option, sessions use descending cost while daily, weekly, and monthly sections stay chronological (ascending).

## Command Options

### Session ID Lookup

Get detailed information about a specific session:

```bash
# Query a specific session by ID
ccusage claude session --id <session-id>
ccusage codex session --id <session-id>

# Get JSON output for a specific session
ccusage codex session --id <session-id> --json

# Short form using -i flag
ccusage codex session -i <session-id>
```

**Use cases:**

- Building custom statuslines that show current session costs
- Creating scripts that monitor specific conversation expenses
- Debugging or analyzing individual conversation patterns
- Integrating session data into development workflows

### Date Filtering

For Claude Code, filter session usage by the local date of each entry:

```bash
# Show sessions active since May 10th
ccusage claude session --since 20260510

# Show sessions active in a specific date range
ccusage claude session --since 20260501 --until 20260516

# Show only recent sessions (last week)
ccusage claude session --since $(date -d '7 days ago' +%Y%m%d)
```

For `ccusage claude session` and the Claude rows of `ccusage session`, date filters are applied before session totals are calculated, so token and cost totals represent only the entries inside the selected window. A session that continues past `--until` still shows its usage from inside the window. Both bounds are inclusive, and `--timezone` determines the local date used for filtering.

### Cost Calculation Modes

```bash
# Use pre-calculated costs when available (default)
ccusage session --mode auto

# Always calculate costs from tokens
ccusage session --mode calculate

# Only show pre-calculated costs
ccusage session --mode display
```

### Model Breakdown

See per-model cost breakdown within each session:

```bash
ccusage claude session --breakdown
```

Each session row is followed by one `└─` row per model. This excerpt from a 120-column terminal keeps the first session, `sess-beta-1`, with its model rows; the other sessions are omitted:

```text
┌──────────┬───────────────┬───────────┬───────────┬─────────────┬────────────┬────────────┬────────────┬──────────────┐
│ Session  │ Models        │     Input │    Output │       Cache │ Cache Read │      Total │ Cost (USD) │ Last         │
│          │               │           │           │      Create │            │     Tokens │            │ Activity     │
├──────────┼───────────────┼───────────┼───────────┼─────────────┼────────────┼────────────┼────────────┼──────────────┤
│ sess-be… │ - opus-4      │     2,353 │       854 │         250 │     16,000 │     19,457 │      $0.57 │ 2026-01-02   │
│          │ - sonnet-4    │           │           │             │            │            │            │              │
├──────────┼───────────────┼───────────┼───────────┼─────────────┼────────────┼────────────┼────────────┼──────────────┤
│ └─       │               │     1,453 │       454 │          50 │      9,000 │     10,957 │      $0.51 │              │
│ sonnet-4 │               │           │           │             │            │            │            │              │
├──────────┼───────────────┼───────────┼───────────┼─────────────┼────────────┼────────────┼────────────┼──────────────┤
│ └─       │               │       900 │       400 │         200 │      7,000 │      8,500 │      $0.06 │              │
│ opus-4   │               │           │           │             │            │            │            │              │
├──────────┼───────────────┼───────────┼───────────┼─────────────┼────────────┼────────────┼────────────┼──────────────┤
│ Total    │               │     8,207 │     3,659 │       2,500 │     44,350 │     58,716 │      $0.85 │              │
└──────────┴───────────────┴───────────┴───────────┴─────────────┴────────────┴────────────┴────────────┴──────────────┘
```

### JSON Output

Export session data as JSON for further analysis:

```bash
ccusage session --json
```

Each unified session row carries its `agent`, and `period` holds the session ID. This excerpt keeps the Claude session `sess-beta-1`; `totals` covers the complete report:

```json
{
	"session": [
		{
			"agent": "claude",
			"cacheCreationTokens": 250,
			"cacheReadTokens": 16000,
			"inputTokens": 2353,
			"metadata": {
				"lastActivity": "2026-01-02T10:00:00.000Z"
			},
			"modelBreakdowns": [
				{
					"cacheCreationTokens": 50,
					"cacheReadTokens": 9000,
					"cost": 0.5098565,
					"inputTokens": 1453,
					"modelName": "claude-sonnet-4-20250514",
					"outputTokens": 454,
					"storedCost": 0.5
				},
				{
					"cacheCreationTokens": 200,
					"cacheReadTokens": 7000,
					"cost": 0.05775,
					"inputTokens": 900,
					"modelName": "claude-opus-4-20250514",
					"outputTokens": 400
				}
			],
			"modelsUsed": ["claude-opus-4-20250514", "claude-sonnet-4-20250514"],
			"outputTokens": 854,
			"period": "sess-beta-1",
			"totalCost": 0.5676065,
			"totalTokens": 19457
		}
	],
	"totals": {
		"cacheCreationTokens": 17865,
		"cacheReadTokens": 1311467,
		"inputTokens": 1348649,
		"outputTokens": 58942,
		"totalCost": 28.93028592500002,
		"totalTokens": 2740360,
		"unpricedModels": [
			"GLM-5.3",
			"[openclaw] openclaw-mystery-1",
			"[openclaw] unknown",
			"[pi] pi-mystery-1",
			"[pi] pi-mystery-2",
			"amp-mystery-1",
			"antigravity-model-77",
			"antigravity-mystery-1",
			"claude-sonnet-4-20250514",
			"cline-mystery-1",
			"codebuff-mystery-1",
			"codex-mystery-1",
			"copilot-mystery-1",
			"droid-mystery-1",
			"dsh-mystery-1",
			"gemini-mystery-1",
			"goose-mystery-1",
			"gpt-unknown",
			"grok-mystery-1",
			"grok-unknown",
			"hermes-mystery-1",
			"kilo-mystery-1",
			"kimi-mystery-1",
			"model_placeholder_m499",
			"mystery-model-9000",
			"opencode-mystery-1",
			"qwen-mystery-1",
			"unknown",
			"zcode-mystery-1"
		]
	}
}
```

`ccusage claude session --json` uses the Claude shape instead: a `sessions` array whose rows carry `sessionId`, `projectPath`, `firstActivity`, and `lastActivity` at the top level. See [JSON Output](/guide/json-output#session-reports).

### Offline Mode

Use cached pricing data without network access:

```bash
ccusage session --offline
# or short form:
ccusage session -O
```

## Analysis Use Cases

### Identify Expensive Conversations

Session reports help you understand which conversations are most costly:

```bash
ccusage session
```

Look at the top sessions to understand:

- Which types of conversations cost the most
- Whether long coding sessions or research tasks are more expensive
- How model choice (Opus 4.1 vs Sonnet 4.5) affects costs

### Track Conversation Patterns

```bash
# See recent conversation activity
ccusage session --since 20260510

# Compare different time periods
ccusage session --since 20260501 --until 20260515  # First half of month
ccusage session --since 20260516 --until 20260531  # Second half of month
```

### Model Usage Analysis

```bash
# See which models you use in different conversations
ccusage session --breakdown
```

This helps understand:

- Whether you prefer Opus 4.1 for complex tasks
- If Sonnet 4.5 is sufficient for routine work
- How model mixing affects total costs

### Budget Optimization

```bash
# Export data for spreadsheet analysis
ccusage session --json > sessions.json

# Find sessions above a certain cost threshold
ccusage session --json | jq '.session[] | select(.totalCost > 50)'
```

## Tips for Session Analysis

### 1. Cost Context Understanding

Session costs help you understand:

- **Conversation Value**: High-cost sessions should provide proportional value
- **Efficiency Patterns**: Some conversation styles may be more token-efficient
- **Model Selection**: Whether your model choices align with task complexity

### 2. Usage Optimization

Use session data to:

- **Identify expensive patterns**: What makes some conversations cost more?
- **Optimize conversation flow**: Break long sessions into smaller focused chats
- **Choose appropriate models**: Use Sonnet 4.5 for simpler tasks, Opus 4.1 for complex ones

### 3. Budget Planning

Session analysis helps with:

- **Conversation budgeting**: Understanding typical session costs
- **Usage forecasting**: Predicting monthly costs based on session patterns
- **Value assessment**: Ensuring expensive sessions provide good value

### 4. Comparative Analysis

Compare sessions to understand:

- **Task types**: Coding vs writing vs research costs
- **Model effectiveness**: Whether Opus 4.1 provides value over Sonnet 4.5
- **Time patterns**: Whether longer sessions are more or less efficient

## Responsive Display

Session reports adapt to your terminal width:

- **Wide terminals**: Show the full table when it fits
- **Narrow terminals**: Use a compact layout; `--compact` also selects it

When in compact mode, ccusage displays a message explaining how to see the full data.

## Related Commands

- [All Sources (Default)](/guide/all-reports) - How unified views work
- [Daily Usage](/guide/daily-reports) - Usage aggregated by date
- [Monthly Usage](/guide/monthly-reports) - Monthly summaries
- [Claude Code](/guide/claude/) - Claude Code-specific setup and features

## Next Steps

After analyzing session patterns, consider:

1. [Daily Usage](/guide/daily-reports) to see how session patterns vary by day
2. [Monthly Usage](/guide/monthly-reports) to compare longer-term patterns
3. [Claude Code](/guide/claude/) for Claude Code-specific setup and features
