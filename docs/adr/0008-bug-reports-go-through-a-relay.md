# ADR-0008: Bug reports are sent through a relay the owner runs

- **Status:** Proposed
- **Date:** 2026-11-28
- **Deciders:** Jakub Kodajek

## Context

The first version of "Report a bug" wrote a ZIP into a reports folder each
user had to set in Settings (a shared Drive or iCloud folder), or to a place
chosen with Save as. Several colleagues will use the app and none of them
should configure anything: one click sends the report, the owner triages
later. The owner wants the reports in his Google Drive and as issues in his
private GitHub repository.

Forces:

- The app must not carry a credential that gives access to the repository or
  to the Drive (installers can be unpacked).
- Offline first: the app works without a network, and a report made offline
  must not be lost.
- MCP parity: an AI client must be able to send a report too, also when it
  runs the standalone `tectora mcp`.
- `tectora-core` has no network code and no TLS stack today. The only HTTP
  client in the workspace is `reqwest`, pulled in by `tauri-plugin-updater`
  for `tectora-app`.
- Tests must run on Linux without WebKitGTK, where `tectora-app` is excluded.

## Options considered

1. **Keep the shared folder** - no network code, no service; but every user
   has to install a sync client and set a folder, which is what the owner
   rejects.
2. **GitHub API straight from the app** - one hop; but the token would be in
   every installer, issues cannot hold a ZIP of this size, and colleagues have
   no GitHub accounts.
3. **A relay as a Google Apps Script web app under the owner's account**
   (chosen) - free, no server to run, runs as the owner so it can write to his
   Drive and hold the GitHub token in Script Properties; the app holds only
   the endpoint and a shared key. Cons: request-size and quota limits of Apps
   Script, answers always come as HTTP 200 behind a 302 redirect, the shared
   key is extractable.
4. **A small hosted service (Cloudflare Worker, Cloud Run)** - cleaner HTTP,
   real status codes, larger bodies; but an account, billing and a deployment
   to maintain for a handful of reports a month.
5. **E-mail the report** - nothing to deploy; but needs an SMTP credential in
   the app or the user's mail client, and attachments of this size bounce.

Where the HTTP code lives:

- a. In `app/src-tauri` only - no new crate; but untestable on Linux CI, the
  standalone MCP server cannot send, the preview bridge cannot exercise it.
- b. In `tectora-core` behind a feature - one crate fewer; but the core gains
  a TLS stack and an async runtime in its dependency graph.
- c. **A new crate `crates/tectora-relay`** (chosen) - HTTP only, no
  dependency on the core; used by `tectora-mcp` (and through it the app and
  the CLI) and by the preview bridge as a dev-dependency of the core.

## Decision

We choose **option 3 with crate layout c** because it meets "nothing to
configure" without putting any repository or Drive credential into the app
and without a service to operate.

- The app and the MCP server put every report into an outbox under the
  configuration folder (`tectora-core::outbox`, std only) and send it with
  `tectora-relay::send`: one JSON `POST` with the ZIP base64-encoded, the
  shared key and a small allow-listed `meta` object for the issue. Failed
  sends stay queued and are retried with backoff.
- The relay (`integrations/report-relay/Code.gs`) checks the key, size and
  rate limits, stores the ZIP in the owner's Drive folder and opens the issue
  from `meta`. It is idempotent by report id.
- The endpoint URL and the key are compiled in with `option_env!` from the
  GitHub Actions secrets `TECTORA_REPORT_URL` and `TECTORA_REPORT_KEY`.
  Builds without them cannot send and offer Save as only.
- The `reports_dir` setting is removed (it never shipped).
- `reqwest` and `base64` become direct dependencies of the new crate; both
  are already in `Cargo.lock`, and the change must not add a third-party
  package.

## Consequences

- Positive: colleagues configure nothing; reports arrive as issues with a
  Drive link; the token stays in the owner's script; the core stays free of
  network code; the queue and the client are testable separately (fake sender,
  local mock relay with the 302 flow).
- Negative / risks:
  - The shared key is not a secret once an installer is public. Abuse is
    bounded by the script's day limits and byte budget; rotating the key
    needs a release, and older installs then queue reports until updated.
  - Apps Script limits (request size, run time, daily quotas) are outside our
    control; the upload cap (20 MB planned) must be confirmed with a probe.
  - The app now makes an outbound request to a second host (besides the
    update check). It happens only after the user presses Send, or to retry
    such a report.
  - A new workspace crate, and a Google-side script that is deployed by hand
    and versioned in the repository.
  - Customer data leaves the computer inside the ZIP (to the owner's Drive).
    The issue text is built from an allow-list that excludes customer name
    and address.
- Follow-ups: `docs/bug-reports.md` (owner setup), the two repository
  secrets, a note in `docs/releasing.md`, the architecture data flow, and a
  decision on the open questions in
  `target/work/bug-report/plan-delivery.md` (job name in the issue, who
  reported, release without secrets).

## Amendment 2026-11-30 (audit round 22; status unchanged, for the owner to accept)

The round-22 audit (ARCH-2101) found that the issues went to the public
repository by default, with the job name and the reporter's name, and that an
AI client could send a report with no step by the user. Implemented as the
recommended answers to the owner's open questions 1 to 4 and 9:

- **Issues only in a private repository.** `GITHUB_REPO` has no default and is
  required; before an issue the relay asks GitHub whether the repository is
  private (kept 6 hours) and opens none in a public one (`issue:
  error:public_repo` on the Drive file, retried by the sweep once fixed,
  without using up the report's tries). `setup()` logs `private: true|false`
  and stops on a public repository.
- **The issue is thin.** The description and the technical fields only. The
  job name and the colleague's typed name stay in the ZIP on Drive
  (`report.json` `job.name`, `reporter_name`); the app no longer sends them in
  `meta`, and the relay ignores them from older apps.
- **"Customer name and address" is unticked by default** in the app, as over
  MCP. Unticked, the customer's names and addresses are also replaced in the
  change-log summaries, the job's name and notes, file names of drawings not
  included are hidden, and local paths are replaced everywhere (ARCH-2103,
  HUNT-2103).
- **An AI never sends a report.** `create_bug_report` over MCP queues the
  report as `held` (sidecar `needs_user`); no drain sends it - neither
  `send_bug_reports` over MCP nor the app's background drain - until the
  colleague presses Send on its row (or Send now) in the app. The app's live
  status says that an AI prepared a report (UX-2103). The MCP tool still
  exists and does everything but the consent; `docs/ui-mcp-parity.json`
  records the consent as user-only.
- **The dialog never waits for the network** (ERR-2101): the report is queued
  and the background drain is woken; the outcome comes as a toast.

Consequence: an AI-prepared report reaches the developers only after a
colleague looked at the list.

Round 23 (owner decision 4, 2026-11-30): what the colleague looks at is the
report itself. A held row shows the AI's description (quoted) and what it
contains (the job, the customer's name and address, the number of
drawings); Send now sends only the colleague's own reports, a held one goes
only by its row's Send; at most 5 held reports wait at once and they never
take the room of the colleague's own (`outbox_full` for the AI's sixth); the
list offers "Discard the AI's reports". A build that cannot send says the
report is kept here, to be saved as a file. A standalone `tectora mcp` with no app open
leaves its reports in the shared outbox until the app is opened.

## Sources

- Apps Script web apps: `doPost(e)` event object (`e.postData.contents`, no
  request headers), `ContentService` answers served through a redirect to
  `script.googleusercontent.com`:
  https://developers.google.com/apps-script/guides/web and
  https://developers.google.com/apps-script/guides/content
- Apps Script quotas: https://developers.google.com/apps-script/guides/services/quotas
- GitHub fine-grained personal access tokens and the Issues permission:
  https://docs.github.com/en/rest/issues/issues#create-an-issue
- `Cargo.lock`: `reqwest 0.13.5` (through `tauri-plugin-updater 2.14.1`),
  `base64 0.23.1`.
- The request-size limit for web app `POST` bodies is not confirmed by these
  sources; the plan measures it (probe, step 9).
