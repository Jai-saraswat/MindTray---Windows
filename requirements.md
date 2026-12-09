# MindTray product requirements

Status: Final v1.0 implementation baseline  
Target: Windows 11 desktop  
Primary user: A person who wants to understand how their computer routines relate to their reported mood and energy.

## Product boundary

MindTray is a per-user Windows 11 x64 tray application with a local browser dashboard. It observes the signed-in user's computer routine and compares it with voluntary mood and energy check-ins. The tray process operates while the app is running in the user's Windows session. Lock, sleep, shutdown, pause, and unobserved time are represented as collection gaps. The dashboard is the primary interface for history, check-ins, insights, settings, and data controls.

All FRs and NFRs below are mandatory for v1. Acceptance criteria govern completion and must remain intact if an implementation is replaced. Later capabilities are additive. Any intentional baseline change requires a recorded decision and explicit approval.

## Functional requirements

| ID | Requirement | Acceptance check |
|---|---|---|
| FR-01 | Provide a tray icon, Open Dashboard action, settings, pause/resume, and Quit. Closing the browser tab leaves the collector running. | Close the dashboard tab, use the PC, and reopen it from the tray. The timeline includes the interval. Quit stops collection. Relaunching keeps one instance and one collector. |
| FR-02 | Explain collection on first run. Let the user opt into tracking and independently enable launch at sign-in. | A clean install records no activity before opt-in. Disabling startup prevents autolaunch at the next sign-in. |
| FR-03 | Record coarse active and idle intervals for the current Windows session. Respect lock, suspend, restart, and tracking pause boundaries. | A study session interrupted by lock and sleep produces separate intervals. The unobserved period appears as a gap. |
| FR-04 | Record timestamped, optional mood and energy check-ins using simple labelled scales. Allow edit and deletion. | Add, edit, and delete a check-in. The timeline and dependent summaries reflect the change. |
| FR-05 | Present a daily timeline with activity, breaks, collection gaps, and check-ins. | A session crossing midnight is split between the relevant local days. Missing coverage is visually distinct from observed idle time. |
| FR-06 | Compare weekly routines with self-reported mood and energy. Show dates, counts, and the periods compared. Suppress comparisons below a documented evidence threshold. | A fixture with sufficient observations generates an explainable comparison. A fixture with sparse check-ins shows insufficient data. |
| FR-07 | Offer optional, dismissible reminders and a weekly routine experiment. Respect quiet hours, lock state, and snoozing. | During quiet hours no reminder appears. Starting and ending an experiment preserves the chosen routine and displays observed check-ins. |
| FR-08 | Allow a local data export and deletion of stored history. | Export contains the chosen date range. Deletion clears selected records and derived summaries, and restarting does not restore them. |
| FR-09 | Start the local API and serve the bundled dashboard from the tray process. The tray opens the dashboard directly and reports startup or port errors. | Install on a Windows user account without Node.js, open the dashboard from the tray, and verify that a port conflict gives an actionable error and can be retried. Quit closes the listener. |
| FR-10 | Show collector state and last successful observation. Persistent settings cover tracking, startup, reminders and quiet hours. | Change settings, restart, and verify them. A failed collector shows unavailable status, preserves prior records, and resumes with an explicit gap. |
| FR-11 | Show a clear installation, update, and removal flow for the supported user account. | Install and launch as a standard user, upgrade over a prior test build without losing history, then uninstall and verify processes, startup entry, and listener are gone. Explain how retained user data can be removed. |

## Behavioral rules

- A record is active when an observed, unlocked session has recent keyboard or pointer activity. Use a five-minute idle threshold as the v1 default. Idle measures computer input inactivity and carries no claim about attention, work, or sleep.
- Track UTC start and end instants and report in the Windows local timezone selected when the dashboard opens. Split intervals at local day boundaries using elapsed time. Keep unknown time separate from active and idle totals. On crashes or missed observations, close the interval at the last confirmed observation and resume at the next valid one.
- Use separate five-point labelled scales for mood and energy. A check-in may contain either value or both. One daily value per dimension is used for comparisons, selected from the latest check-in containing that dimension. The timeline retains all check-ins.
- The first weekly comparison groups the previous seven completed local dates by whether they contain a continuous active block of at least 90 minutes. Count only days with at least two hours of observed active or idle coverage and a rating for the dimension being compared. Require at least three qualifying days per group. Show group counts, dates, and median ratings. State that the comparison is observational.
- Offer one experiment at a time. The initial experiment lets the user try a break reminder during long computer sessions and compare available check-ins before and during the experiment using the same coverage and minimum-count rules. Allow cancellation and snoozing. Default reminders off. Suppress reminders during lock, pause, and quiet hours.
- Export the selected local date range as versioned JSON containing intervals and check-ins. Clip intervals to the selected boundaries. On deletion, apply the same date rules, clear or recompute derived records transactionally, and stop queued computations from recreating deleted history. Previously exported files remain under the user's control.

## Non-functional requirements

These are release criteria. Record actual results on the target Acer laptop before making performance claims.

| ID | Requirement | Verification |
|---|---|---|
| NFR-01 | Work offline after installation. Core features store data locally and require no account or network. | Disable networking and complete FR-03 through FR-06. |
| NFR-02 | Protect privacy by design. Exclude key contents, screenshots, browser URLs, and window titles from collection. Keep check-ins and activity payloads out of logs. | Review collectors and inspect database, export format, and logs using fixture data. |
| NFR-03 | Keep steady-state tray overhead low. Initial targets are median CPU below 1% over 30 minutes with the dashboard closed and warm dashboard load p95 below 500 ms across 30 measured loads. | Report app CPU, peak working set, and latency on the test machine. |
| NFR-04 | Recover cleanly after crashes, sleep, and reboot. Preserve committed records and avoid duplicate or invented intervals. | Kill and restart during collection. Verify durable records and explicit gaps on the timeline. |
| NFR-05 | Handle timestamps consistently. Store instants in UTC and apply documented local-time rules for daily reports. | Test a midnight boundary, daylight-saving transition, and timezone change. |
| NFR-06 | Support keyboard navigation, screen-reader labels, high contrast, and a non-colour indicator for status. | Complete a check-in using keyboard and Narrator at normal and increased Windows scaling. |
| NFR-07 | Keep the domain testable without Windows APIs or SQLite. Use synthetic fixtures in CI and version database migrations. | Run independent domain tests, SQLite migration tests, and a Windows build and smoke test. |
| NFR-08 | Treat check-ins as self-reports and comparisons as observations. Explain the underlying data and allow users to dismiss suggestions. | Review all generated card text and confirm each comparison links to its source observations. |
| NFR-09 | Bind only to the loopback interface. Protect personal data and state changes using a per-launch authenticated browser session and same-origin request validation. Keep credentials out of persistent logs and grant no wildcard CORS access. | Verify requests from a second machine fail, unauthenticated local data requests are rejected, foreign-origin requests cannot mutate data, and restarting the process invalidates old sessions. |
| NFR-10 | Ship a self-contained Windows installer with bundled dashboard assets and documented install, recovery, data export, deletion, and uninstall steps. | Install from the release artifact on a clean supported Windows 11 x64 test profile and repeat the end-to-end offline acceptance flow. |

## Release gate

1. Link each FR and NFR to a passing automated or manual result. Record the build, Windows version, and machine used.
2. Run a Windows smoke test from the installer. Opt in, close the browser, use the PC through an active block, lock and resume, reopen the dashboard, add a check-in, export, delete, and quit.
3. Verify network isolation, unauthorized access handling, restart recovery, and the performance targets. Missing measurements or failing mandatory checks keep the release open.
4. Document the installation and data controls in the README. Keep real activity and check-ins out of shared fixtures.

## Repository convention

The reference is Umbraco-CMS. Mirror its separation of production modules under src, tests under tests, engineering scripts under build and tools, and configuration at the root. Use Cargo naming and conventions. Choose this initial structure when implementation starts.

- src/mindtray-desktop owns the Windows tray process and starts the local HTTP server.
- src/mindtray-local-api owns Axum routes and serves the bundled frontend.
- src/mindtray-web owns the React, TypeScript, and Vite dashboard.
- src/mindtray-core owns activity intervals, check-ins, and insight rules.
- src/mindtray-platform-windows owns Windows signal adapters.
- src/mindtray-persistence-sqlite owns tables, queries, and migrations.
- tests contains cross-component fixtures and integration tests. Crate unit tests stay near the Rust code.
- build holds packaging and build scripts. tools holds developer utilities. Add templates when the project has a template to distribute.
- Cargo.toml defines the workspace and shared dependencies. Cargo.lock pins dependencies for reproducible builds. rust-toolchain.toml pins the Rust toolchain. Keep shared style and Git behavior in .editorconfig, .gitattributes, and .gitignore.

## Copilot learning workflow

- Use .github/copilot-instructions.md for the repository map and requirements. Use path-specific .github/instructions files as technologies diverge.
- Add a project skill under .github/skills/implement-requirement/SKILL.md when first implementing a requirement. Its workflow should explain the relevant API and tradeoffs, identify one acceptance test, propose a small change, and summarize verification.
- Use .github/workflows for CI and .vscode for editor settings and tasks. Configure MCP only if a task needs a trusted external capability, using the configuration appropriate to the selected VS Code harness.
- First implementation prompt: Explain FR-01 and why closing the browser tab leaves the tray process alive. Show which code belongs in the desktop module, propose the smallest change, and walk through the acceptance checks.

## Local dashboard architecture

Rust is the base language for the Windows collector, process lifecycle, insight rules, and Axum HTTP API. TypeScript is the dashboard language. Package the Vite build with the desktop installer and serve it from the same origin as the API. The installed app starts both the collector and local server. Use a loopback address, for example http://127.0.0.1:8765, and report port conflicts explicitly. Use a per-launch local session, validate Host and Origin, and protect write routes against cross-site requests. Closing the browser tab leaves collection active. Quit stops collection and the local server.

## Later scope

Wearables, cloud sync, a hosted dashboard, PostgreSQL, Kafka, machine-learned mood prediction, and phone or macOS clients are outside the v1 baseline. The localhost Axum API is mandatory in v1.

## References

- https://github.com/umbraco/Umbraco-CMS/blob/main/CLAUDE.md
- https://code.visualstudio.com/docs/agents/reference/custom-instructions-reference
- https://code.visualstudio.com/docs/agents/reference/agent-skills-reference
- https://code.visualstudio.com/docs/agents/reference/mcp-configuration
