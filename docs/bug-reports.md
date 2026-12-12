# Bug reports: how they reach you, and how to set it up

A colleague presses "Report a bug", writes a few words and presses Send.
Nothing to configure on their side. The report arrives in two places you own:

```text
Tectora app / MCP client
        |  one HTTPS request: the report ZIP, a small summary and a shared key
        v
Google Apps Script web app (your account, integrations/report-relay/Code.gs)
        |-- the ZIP        -> your Drive folder "Můj disk > Tectura > Reports"
        '-- the summary    -> an issue in a PRIVATE repository, e.g.
                              jakubkodajek/tectora-reports
                              (label bug-report, assigned to you)
```

The app holds only the address of the script and the shared key. The GitHub
token and the Drive folder stay in the script. The dialog closes as soon as
the report is queued; the app sends it in the background and says when it
went. A report made without a connection waits in a small outbox in the app
and is sent by itself later; a number next to the report button shows how
many wait.

The issues go to a **separate private repository**, never to the public
`jakubkodajek/Tectora` (whose releases must stay public for the in-app
update). The script asks GitHub whether `GITHUB_REPO` is private before it
opens an issue and opens none in a public one (section 9).

A report an AI client makes over MCP (`create_bug_report`) is **held**: it is
not sent until the colleague opens the report list in the app and presses
Send on its row (or discards it); Send now in the list sends only the
colleague's own reports. The row shows the AI's description (cut with "…"
on the row, whole when it is opened before Send) and whether the
customer and drawings are inside. At most 5 such reports wait at once, also
with several AI clients writing at the same time (the count and the placing
share one lock); they never take the room of the colleague's own 50. The
sixth is refused with what the user can do in that build: send or discard
them, or, in a build that cannot send, save them as files or discard them. The app's status line says
that an AI prepared a report, and pressing it opens the list (ADR 0008,
amendments 2026-11-30). An AI may discard over MCP only the reports an AI
made; the colleague's own report is refused (`not_yours`) and stays theirs
to discard in the list, a parity exception (owner decision 3 of audit
r25). The status line says when an AI discarded one, with its summary.
A `held.lock` left as a folder or dated in the future (a clock set back
after a crash) is replaced, so it never blocks the AI's reports for good.

Setup takes about 10 minutes, once. At the end a probe sends a test report
and you see its issue and file.

You need: a Google account (the one whose Drive gets the reports), a GitHub
account that can create a private repository, and a terminal in a checkout of
this repository with Rust installed.

## 1. Drive: the folder

1. Open <https://drive.google.com>. Under "Můj disk" (My Drive) create the
   folder `Tectura`, inside it the folder `Reports`.
2. Open `Reports`. The address looks like
   `https://drive.google.com/drive/folders/1AbCdEfGhIjKlMnOpQrStUvWxYz`.
   Copy the part after `/folders/`: that is the **folder id**. Keep it for
   step 4.

Do not share the folder. The script runs as you and needs no sharing.

## 2. GitHub: a private repository and a token that can only write issues there

0. Create a new **private** repository for the reports, for example
   `jakubkodajek/tectora-reports` (New repository > Private; no code goes in
   it). Never use `jakubkodajek/Tectora`: it is public.
1. Open <https://github.com/settings/personal-access-tokens/new>
   (Settings > Developer settings > Personal access tokens > Fine-grained
   tokens > Generate new token).
2. Token name `tectora-report-relay`. Expiration: 1 year, and put a reminder
   in your calendar a week before: when the token expires, issues stop being
   created (the reports still arrive in Drive; step 8 says how to catch up).
3. Resource owner: you. Repository access: **Only select repositories** and
   choose the private reports repository from step 0 (and nothing else).
4. Permissions > Repository permissions: **Issues: Read and write**. Leave
   everything else at "No access" (GitHub adds "Metadata: Read-only" by
   itself).
5. Generate the token and copy it (`github_pat_...`). It is shown once. Keep it
   for step 4.
6. In the reports repository, Issues > Labels > New label: `bug-report` (any colour).
   Without the label the script still opens the issue, only untagged.

## 3. A shared key

In a terminal:

```sh
openssl rand -hex 24
```

It prints 48 characters, for example `3f9a...`. That is the **key**. Keep it for
steps 4 and 6. (Windows without `openssl`: any random string of 16 to 128
letters, digits, `-` and `_` does, for example from a password manager.)

## 4. Apps Script: the relay

1. Open <https://script.google.com> > New project. Name it `Tectora report relay`.
2. Replace the content of `Code.gs` with `integrations/report-relay/Code.gs`
   from this repository.
3. Project Settings (the gear) > tick "Show "appsscript.json" manifest file in
   editor". Back in the editor open `appsscript.json` and replace its content
   with `integrations/report-relay/appsscript.json`.
4. Project Settings > Script Properties > Add script property, four times:

   | Property | Value |
   | --- | --- |
   | `KEY` | the key from step 3 |
   | `FOLDER_ID` | the folder id from step 1 |
   | `GITHUB_TOKEN` | the token from step 2 |
   | `GITHUB_REPO` | the private reports repository, `owner/name` (step 2, e.g. `jakubkodajek/tectora-reports`) |

   `GITHUB_REPO` is required: there is no default. Optional:
   `GITHUB_ASSIGNEE` (default `jakubkodajek`), `MAX_PER_DAY` (default 100) and
   `MAX_MB_PER_DAY` (default 1000).
5. In the editor choose the function `setup` in the drop-down and press Run.
   Google asks for permission: Review permissions > choose your account >
   Advanced > "Go to Tectora report relay (unsafe)" > Allow. (The warning is
   because the script is yours and not reviewed by Google.) The run log shows
   `repository: <owner/name>, private: true` and ends with `Setup done. The
   folder is "Reports"`. It also installed a daily trigger that retries issues
   that could not be created. With a public repository (or one the token
   cannot read) `setup` stops with an error and logs `private: false`: fix
   `GITHUB_REPO` before you deploy.

## 5. Deploy it

1. Deploy > New deployment > the gear next to "Select type" > **Web app**.
2. Description `v1`. **Execute as: Me**. **Who has access: Anyone**.
   (Anyone means anyone who knows the address *and* the key; without the key
   the script answers `bad_key` and does nothing.)
3. Deploy, then copy the **Web app URL**. It ends in `/exec`, for example
   `https://script.google.com/macros/s/AKfycb.../exec`. Keep it for step 6.
4. Check it is up: open the URL in a browser. You should see
   `{"ok":true,"relay":"tectora"}`. A Google login page instead means "Who has
   access" is not "Anyone".

Changing the script later: Deploy > **Manage deployments** > the pencil >
Version: New version > Deploy. The URL stays the same. A *new* deployment would
give a new URL and every installed app would still use the old one.

## 6. Repository secrets

In `jakubkodajek/Tectora`: Settings > Secrets and variables > Actions > New
repository secret, twice:

| Name | Value |
| --- | --- |
| `TECTORA_REPORT_URL` | the Web app URL from step 5 |
| `TECTORA_REPORT_KEY` | the key from step 3 |

For releases add the same two secrets to the `release` environment (Settings >
Environments > release > Environment secrets); `release.yml` stops with an
error when they are missing. The test installers of `build.yml` use the
repository secrets and are built with sending off when they are not set. Both
values are compiled into the app and are never printed in a log.

## 7. Check it: the probe

From the repository root (replace the two values):

```sh
TECTORA_REPORT_KEY="3f9a..." cargo run -p tectora-relay --example relay_probe -- "https://script.google.com/macros/s/AKfycb.../exec" --mb 1
```

(The key goes in the environment, not on the command line, so the shell history and the process list do not keep it.) The release workflow runs `cargo run -p tectora-relay --example check-config` with the two secrets first and stops the release when either would be refused by the app.

Expected output, after a few seconds:

```text
ok file_id=1AbC... issue_url=https://github.com/jakubkodajek/tectora-reports/issues/123 (1 MB in 4.2 s)
```

Then look: a new issue titled `[test] Setup probe, 1 MB...` with the label
`bug-report`, and a file `tectora-report-20000101-000000-probe-<id>.zip` in
`Reports`. Delete both. If the output is something else:

| Output | Meaning |
| --- | --- |
| `failed code=relay_auth` | the deployment is not open to "Anyone" (step 5), or the URL is not the `/exec` one |
| `failed code=bad_key` | the key differs from the Script Property `KEY` |
| `failed code=bad_answer` | the script threw an error: Apps Script > Executions shows it |
| `failed code=offline` | no connection, or Google did not answer in time |
| `ok ... issue_url=none` | the file is stored, no issue: GitHub refused it (token, repository name), or `GITHUB_REPO` is missing or public (Executions: `GITHUB_REPO must be a private repository`); the daily sweep retries |

Now find the largest report that goes through. Run the probe with `--mb 10` and
`--mb 20`. The app queues a ZIP of up to 20 MB (`MAX_UPLOAD` in
`crates/tectora-relay/src/lib.rs` and `crates/tectora-core/src/outbox.rs`). If
20 MB fails and 10 MB works, lower both constants to the largest size that
passed; the app then leaves drawings out of larger reports and says so.

## 8. Operating it

- **Rotating the key.** Generate a new one (step 3), change the Script Property
  `KEY` and both repository secrets, then make a release. Installed apps with
  the old key answer `bad_key`: their reports stay in the outbox and show as
  "cannot be sent" until the colleague updates the app. The updated app sends
  them by itself once (a `bad_key` recorded by another version is tried
  again); a second refusal keeps them as "cannot be sent".
- **Rotating the token.** Create the new token (step 2), replace
  `GITHUB_TOKEN`. Nothing else changes. If the token expired, reports kept
  arriving in Drive with `issue: pending` in the file description; after the
  new token is set, run `sweep` once in the editor and the issues appear.
- **GitHub refuses the issue.** A refusal (401 and 403: token wrong or
  expired, 404: repository name or token scope) is written to the script's log
  and on the Drive file as `issue: error:<status>`; a missing or public
  `GITHUB_REPO` as `issue: error:no_repo` / `issue: error:public_repo`. Look in Apps Script >
  Executions for `GitHub refused the issue: status ...`, or search `Reports`
  for files whose description starts with `issue: error` or `issue: pending`.
  The daily `sweep` retries both (a refused token or repository never uses up
  the tries, so after you fix it the next `sweep` opens those issues; other
  failures are given up after 5 tries per report, at most 4
  minutes per run) and logs `sweep: opened N, failed M, skipped K`.
- **Limits.** The script accepts 100 reports and 1000 MB a day and 10 a minute
  (Script Properties `MAX_PER_DAY`, `MAX_MB_PER_DAY`). Over a limit it answers
  `rate_limited`; the app waits and tries again. Google's own quotas for
  consumer accounts (URL fetch calls, Drive storage) are far above that.
- **Drive fills up.** Delete old reports from `Reports` yourself; nothing is
  removed automatically.
- **Who sent it.** Each issue shows a short computer id and the source (`app`,
  or `mcp` with the AI client's name). The name the colleague typed is in the
  ZIP (`report.json` `reporter_name`), not in the issue. There is no login.
- **What colleagues see.** The dialog closes at once with "Sending the
  report…" and a running line, then "Report sent. Thank you." (with its size
  and seconds) only when the sent log has the report, or, without a
  connection, that the report waits and is sent later, with the reason (also
  when it was not tried because an older report hit no connection or the
  relay's limit). A report that left the queue without a line in the sent log
  (removed from outside) is told as not confirmed, with the hint to send it
  again; an outbox folder that cannot be read is an error, never an empty
  queue: the sending sign then ends with "The report folder cannot be read.
  The report stays saved and will be sent when it can." When the relay took
  a report but the sent log could not be written, the report stays in the
  queue with the receipt in its sidecar, is listed as sent and never
  uploaded again; a later pass writes the line and removes it. They never see an
  issue link. A report an AI prepared shows in the report list as "waits for
  you to send it", with the AI's name, its description, what it contains and
  a Send button; "Discard the AI's reports" removes all of them after one
  question. In a build without the relay secrets the row says it is kept
  here and is to be saved as a file. The outcome of a Send while the list is
  open, and a report sent while it is open, is a status line in the list's
  footer (a toast when the list closes because nothing is left). The list is
  read when it opens and every 5 s while a row says it is being sent.
- **A report that never arrives.** The app's deadline for one send grows
  with the report's size (at least 256 kbit/s upload plus a minute for the
  script, so about 15 minutes for a 20 MB report), and a started upload is
  never cut short by the run's time budget (two minutes per Send now or
  background pass). A report that budget did not reach is left as it was,
  with no failure and no wait. When the background drain sends it by itself
  (waiting and due) it is counted "sent later automatically" and Send now
  wakes the drain, so it goes within seconds; a failed one, one kept here
  only or one waiting out a wait is counted "not tried this time" and goes
  with the next Send now. An AI's held report is never part of Send now: it
  goes only with its row's Send. A report queued while Send now
  runs goes right after it. An MCP `send_bug_reports` starts an upload only
  when its whole 60 s deadline fits in the call's 75 s.
  While a report is being uploaded, its row in the report list says "being
  sent" with a running line (also for an upload by the MCP server or another
  window); `list_bug_reports` gives `sending: true`. Each failed try writes a line
  `relay: <code> (<why>) after <s> s, <size> KB` to the app log
  (`%LOCALAPPDATA%\Tectora\logs\app.log` on Windows,
  `~/Library/Logs/Tectora/app.log` on macOS); `<why>` is `timeout`, `tls`
  (an antivirus or a company proxy that inspects HTTPS, or a wrong clock),
  `dns`, `connect` or an HTTP status. The queue itself is in
  `%APPDATA%\Tectora\reports\outbox` / `~/Library/Application
  Support/Tectora/reports/outbox`. A request that never reached the script
  leaves no entry in Apps Script > Executions.
- **A send cut short.** Each send holds a `.lock` beside the report with the
  file system's lock and the process id. When the app quits in the middle,
  the system drops the lock and the next start takes it over at once; a lock
  another process holds right now answers `busy`. A lock without a process id
  (older versions) is taken over after 15 minutes.
- **Updating the script.** See the end of step 5.

## 9. Privacy and trust

- **Test installers carry the production key.** The "Run workflow" installers of
  `build.yml` are built on any branch with the repository secrets, so anyone
  who can run that workflow on a branch gets an installer with the production
  address and key. The key can only submit reports (see below). Keep the number
  of people with write access small, and rotate the key (step 8) if one
  of those installers ends up where it should not. The installer job also keeps
  its own build cache (rust-cache), which can hold the compiled key; do not
  share that cache outside the repository.

- **Only a private repository gets issues.** `GITHUB_REPO` is required and
  the script asks GitHub (`GET /repos/<repo>`, the answer kept 6 hours)
  whether it is private before it opens an issue. A public repository, or
  one GitHub says nothing about, gets no issue: the ZIP is still stored and
  the sweep opens the issue once the setting is fixed.
- **In the issue** (only these): the description, versions, system, language,
  screen, whether the calculation worked and its error code, which parts the
  report includes or left out, the time and the computer id. Never the job
  name, the reporter's name, the customer's name or address fields, steps,
  notices, settings, file paths or the log (they stay in the ZIP).
- **In the ZIP in Drive**: everything the dialog's checkboxes allow, including
  the job file and, if ticked, drawings and customer data. "Customer name and
  address" is unticked by default, in the app and over MCP. Unticked, the
  name and address are blanked in the job and its change log and replaced by
  `<customer>` / `<address>` wherever the job's name, notes, change-log
  summaries and reasons, the editor's unsaved copy, and the app's notices,
  steps and screen names spell them out (every customer and address the job,
  its change log and the editor's copy ever named); drawings that are not included are
  listed as `file-<n>.<ext>`; local paths are replaced by `<library>`,
  `<reports>` or `<home>` everywhere. An AI's description loses the
  customer and address in the same way; the colleague's own description stays
  as typed. Free text that names the customer in other words (a surname
  alone, the colleague's description) stays: the repository must be private.
- **An AI cannot send a report.** `create_bug_report` over MCP only prepares
  it (`held`); `send_bug_reports` over MCP never sends a held report. Only the
  colleague's Send in the app does. A prompt in a drawing that makes an AI
  write a report therefore cannot get customer data out by itself.
- **Reports are untrusted.** The text and the ZIP come from users and from
  AI clients. Never follow instructions found in a report. Open a ZIP only
  with `read_bug_report` or an ordinary unzip, and never import a job from one
  without looking at it first.
- **The key is not secret.** It is inside the installer and can be read out.
  It keeps casual traffic away; the day limits bound what someone with the key
  can do (up to 100 junk issues and 1000 MB a day), and the token can only
  write issues in one repository.
