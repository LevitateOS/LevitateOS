# EmberOS 1.2 serial 3 — Auditor 11: web console (recweb) and MCP server (recmcp) security

Scope: `tools/recweb/`, `tools/recmcp/`, `recipes/web-console.rhai`, shipped artifacts
under `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`, gate reports
`20261221T092554Z-c0f734b9508b` and `20261221T123018Z-6a57d389524d`, tests/docs.
Date: 2026-12-21. Repo inspected read-only at `lev-wt/final` (4daac15f).

Headline: the transport layers are unusually well built (prompt-gated `su`, Origin/CSRF,
CSP, HMAC-sealed questions, argv-only command construction, fd-based file walks, a
grant-checked root helper with real argument limits). The material problems are (1) the
per-change human question is not enforceable against the agent's own account and the
person-facing texts overstate it, (2) Recipe approval digests are dropped on the
root-helper path, and (3) recweb has never been exercised against an installed EmberOS
in the gate, while its README promises no account lockout that shipped PAM contradicts.

---

## EMBER-MCP-1 — High — confirmed-by-code — The chat question is not a limit on root changes; person-facing texts say it is

Evidence:
- `tools/recmcp/src/helper.rs:494-503` — the root helper validates only that
  `confirmed_by ∈ {None, "person", "host"}` and `by != Browser`. Caller-supplied;
  `helper.rs:19-20` states `by`/`confirmed_by` "decide nothing".
- `tools/recmcp/src/grant.rs:643-648` — sudo rule `{name} ALL=(root) NOPASSWD: NOSETENV: {program} root-helper`
  is usable by **any** process running as that account, including an agent's shell tool.
- Direct-helper chain at `change` level: `recipes.put` (TABLE `helper.rs:89`) writes an
  arbitrary recipe into the system store as root, `recipe.install` with `place=everyone`
  (level `prepare` on two-root, `helper.rs:76`) installs it, `recab.boot-other` +
  `system.restart` (TABLE `helper.rs:73,90`) boot it. On one-root installs the install
  lands in the running system immediately. No question intervenes on this path.
- Person-facing claims: `tools/recmcp/README.md:127-131` "Each change of the running
  system asks the person in the chat"; `grant.rs:853-871` (the text printed when a grant
  is given) "It asks you in the chat before each of these"; `instructions.rs:57` "The
  tools ask the person before a change that needs a yes".
- The honest caveat exists but is contradictory/late: `README.md:133-134` "every program
  of that account can use the grant without it"; `docs/full-systems.md:117-122` "a grant
  means: the agent may do all of this unasked… this document never counts it as a limit"
  — while `full-systems.md:201` (§6) still claims "an unattended agent never restarts
  the computer", which is false for a direct helper caller (`limits::restart` only
  checks uptime ≥120 s and no root run in flight, `limits.rs:889-907`).

Impact: the product premise is an AI administering the machine (often with its own
shell/bash tool, prompt-injectable via web/repo/log text). A prompt injection that
reaches the agent's shell converts an 8-hour `change` grant into unasked root
persistence (poisoned spare root booted next, or running-system install on one-root),
bypassing the exact per-change consent the grant ceremony advertises. `prepare` is
similarly direct-callable including `discard`/`fresh`/`allow_no_unlock`
(`helper.rs:70-71`, `fits()` has no limits check for `recab.copy`), skipping the asks
`ask.rs:289-296` mandates on the MCP path.

Fix: make the question enforceable rather than documentary — e.g. have the helper
require a short-lived HMAC token minted only by the long-running server process after a
yes (the server is `PR_SET_DUMPABLE=0`, `account.rs:17-21`, so a same-uid shell cannot
read its key — the sealed-state machinery in `ask.rs:651-798` shows the pattern).
Failing that, rewrite the grant ceremony, README and `allow` explanation so the first
thing the person reads is "any program running as you, including your agent's shell and
anything that injects into it, can do all of this unasked for 8 hours", fix
`full-systems.md:201`, and default `--for` shorter on one-root installs.

## EMBER-MCP-2 — Medium — confirmed-by-code — Recipe approval digests are dropped on the root-helper path (question↔execution TOCTOU)

Evidence:
- `tools/recmcp/README.md:52-54`: "A yes is for one call, once. `recipe` gets
  `--approve NAME=DIGEST` for every recipe that would run, so a recipe that changed
  after the question starts nothing."
- `tools/recmcp/src/ask.rs:269,280-285` — approvals live in `Binding`/`Context` for the
  server-side prepare, but `helper::Do` carries only `{op, args, by, confirmed_by}`.
- `tools/recmcp/src/helper.rs:504-511` — the helper re-prepares with
  `approvals: Vec::new()`; the TABLE arg whitelist (`helper.rs:67-91`) has no approvals
  field to carry them into the unit.

Impact: for the most dangerous calls (software `for everyone`, `prepare_root`) the
person says yes to facts (digest, hosts, size) computed minutes earlier, and the helper
executes whatever recipe currently stands under that name. Anyone able to swap a system
recipe during the question window (another grant holder, a direct helper caller per
EMBER-MCP-1) gets it installed as root under a stale yes. The digest binding — a
headline safety property — silently applies only to the person's own software.

Fix: add `approvals` to `helper::Do`/TABLE row args, forward into the helper's
`Context`, and let Recipe's `--approve` check run as root before anything starts.

## EMBER-WEB-1 — Medium — confirmed-by-artifact — Shipped PAM faillock makes recweb sign-in a remote account-lockout oracle; README says locking never happens

Evidence:
- `tools/recweb/README.md:46-48`: "No account is ever locked by recweb";
  `tools/recweb/REQUIREMENTS.md:112-113`: "Somebody guessing from another address does
  not keep a person out"; `signin.rs:24-26` designs concurrent-limit logic around not
  locking the owner out.
- Shipped artifact `etc/pam.d/su` → `substack system-auth`; artifact
  `etc/pam.d/system-auth:7,10,11,14` = `pam_faillock.so … deny=5 unlock_time=900`.
  recweb authenticates via `su` (`signin.rs:158-172`), so 5 guesses lock the account
  for 15 minutes for SSH, console and sudo too (pam.d/sudo includes system-auth).
- The 1.2 release notes tout faillock ("five tries and fifteen minutes",
  `docs/website/src/releases/emberos-1.2.json` `new[0]`) without noting the recweb
  interaction. Port 9090 is firewall-closed by default (mitigating), but the documented
  way to use recweb is to open it on a trusted network — i.e. precisely where a LAN
  attacker sits. At one attempt per 4 s (`signin.rs:22`), lockout costs ~20 s.

Impact: unauthenticated LAN attacker repeatedly locks the admin account (availability),
and the docs actively mislead the operator about this. Brute-force resistance is real
(five tries then 15 min), but that is the opposite of the written claim.

Fix: correct README/REQUIREMENTS to state PAM faillock applies via `su` and that recweb
attempts count toward it; consider informing the sign-in page when faillock is the
cause (distinguishable via PAM output/`faillock` tool as root helper) so the owner is
not confused by correct passwords failing.

## EMBER-WEB-2 — Medium — confirmed-by-artifact — recweb has no installed-system exercise in the gate; the refusal/limits suite never runs on EmberOS

Evidence:
- Gate report `20261221T092554Z…`: Ember cells are install/misc/update plus
  `recmcp-one-root pass`. No cell connects to recweb.
- The only recweb assertions anywhere: `testing/install-tests/test-scripts/test-installed-boot.sh:95-97`
  — port 9090 closed in public zone, `recweb.xml` exists, socket enabled, service not
  running. No TLS handshake, sign-in, CSRF, admin elevation or terminal is ever run
  against an installed EmberOS.
- `tools/recweb/REQUIREMENTS.md:17-21,94-101,121-124`: REQ-4..6 were "Verified"
  2026-12-14 on a Rocky dev host with stand-in `recab`/`systemctl`/`recipe`; "Nothing
  here has been seen on an installed EmberOS yet"; Ember PAM explicitly pending.
- `testing/gate.toml:104-109`: `recmcp-limits` and `recmcp-events` are
  `distro = ["levitate"]` desktop-only; Ember gets only `recmcp-one-root` (mutable).
  The two-root `prepare` path and most helper refusals are therefore unexercised on the
  shipped server variant.

Impact: the production claim "administered over SSH and the recweb web console"
(1.2 notes) rests on a prebuilt binary (units byte-identical to source and sha-pinned in
`recipes/web-console.rhai:60-62` — verified in the artifact's parts object) whose
security-critical behaviour (su/sudo prompt gating with sudo-rs, PAM stacks, socket
activation under the real unit) has no end-to-end evidence on the target system.

Fix: add a gate scenario on installed EmberOS (both modes): socket activation →
TLS → wrong-password lockout behaviour → sign-in → CSRF/Origin rejections → admin on/off
→ one "for everyone" change → terminal open/close. Run `recmcp-limits` (or an
Ember-adapted subset) on ember ab.

## EMBER-MCP-3 — Low — confirmed-by-code — All users' root runs (args + output) are readable (and stoppable via recweb) across accounts

Evidence:
- `run.rs:43-44,149,238-245`: root runs in `/var/lib/recmcp-runs` mode 0755, files 0644
  ("everyone may read"); `run.json` carries full `args` (`wire.rs:127-143`).
- `tools.rs` `run_status` (list at `tools.rs:2938`) and `page_read` `runs.list`/`run.read`
  (`tools.rs:3713-3745`) use unfiltered `run::list()`/`run::read()`, while the MCP tasks
  extension correctly owner-filters via `run::mine()` (`tasks.rs:43,76`, `run.rs:713-731`).
- recweb: `session.rs:216-226` person helper reads person+root run dirs;
  `run_follow` has no owner check; `run_stop` (`session.rs:1212-1230`) forwards any root
  run to the admin helper with only `stoppable` checked — (recmcp's own helper at least
  checks owner, `helper.rs:703-717`).

Impact: on a multi-user server, any local account's agent (or any recweb-signed-in user)
can read other users' root-run arguments and output (source addresses/folders, recipe
names, command output tails), and a recweb admin session can stop another user's root
change. Single-person systems are unaffected; the "one list of runs" design is stated
in `run.rs:9` but never reconciled with `mine()`.

Fix: filter `run_status`/`page_read`/recweb list+follow by `record.user == caller`
(root runs by other users hidden), and add the owner check to recweb `run_stop` before
forwarding; or document multi-user visibility as intended in README.

## EMBER-WEB-3 — Low — confirmed-by-code — Sign-in refusal texts enumerate account existence/state

Evidence: `signin.rs:134-142` (root → distinct message), `:307-315` (password expired →
distinct), `:321-326` (restricted shell → distinct), vs `:261-266` (unknown/wrong/no
password → same words). The uniform 4-second delay (`signin.rs:22,105`) equalises
timing, not content. `REQUIREMENTS.md:110-112` claims refusals "say the same" for
unknown/wrong/no-password — true only for those three rows.

Impact: an unauthenticated remote caller who can reach 9090 can enumerate which
usernames exist, are root, are expired, or have restricted shells, at 1 probe/4 s.
Usernames are usually guessable, so impact is modest, but the oracle defeats the
stated anti-enumeration design (`signin.rs:277-279`).

Fix: return the generic no-match text for expired/restricted too (log the real reason,
as already done for no-password accounts), or document the oracle.

## EMBER-WEB-4 — Low — confirmed-by-code — recweb.service ships with no sandboxing at all

Evidence: `tools/recweb/data/recweb.service:18-26` explicitly rejects
`NoNewPrivileges`, `DynamicUser=`, `SystemCallFilter=`, `ProtectSystem=`,
`ProtectHome=`, `PrivateTmp=`, `PrivateDevices=` and every `Restrict*` because helpers
inherit the settings and Recipe/su/sudo need privileges. The service runs as dedicated
`recweb` (nologin, `data/recweb.sysusers:3`, `StateDirectoryMode=0700`).

Impact: a parser bug in the bespoke HTTP/TLS/WebSocket stack yields code exec as
`recweb` (not root, and dumpable=0 blunts same-uid ptrace — `main.rs:18-26`), but with
an unsandboxed view of the whole system and the ability to keep the socket-activated
service alive. Some of the rejected directives are genuinely incompatible (su needs
setuid; helpers need homes and `/dev/pts`), but a compatible subset exists
(`PrivateDevices=` with pts, `ProtectKernel*`, `LockPersonality=`,
`SystemCallArchitectures=native`, `ProtectProc=invisible` — own-`/proc/self/fd` use in
`run.rs:314-317` survives) and is not taken.

Fix: apply the compatible subset; document the remainder as an accepted risk next to
the "open only on a trusted network" guidance.

## EMBER-WEB-5 — Low — confirmed-by-code — Self-signed certificate trains click-through; no HSTS; SANs disclose host addressing

Evidence: `tls.rs:87-106` mints a 2-year self-signed cert for hostname + **every**
interface address (`tls.rs:220-233,264-299`); `http.rs:330-346` common headers have CSP,
nosniff, referrer and cache policy but no `Strict-Transport-Security`. Plain HTTP on the
TLS port 308-redirects (`mod.rs:572-588`), which a network attacker can strip on first
visit. The SSH-tunnel path is documented (`README.md` loopback rules) but the default
experience is "accept this self-signed cert".

Impact: first-visit credential phishing by LAN MITM is indistinguishable from the
normal ceremony; cert SANs fingerprint hostnames/internal IPs to anyone who connects.

Fix: document SSH-tunnel/`ssh -L` as the primary path near the firewall-open
instructions; set HSTS once a real cert is installed (only meaningful then); consider
limiting default SANs to hostname + localhost.

## EMBER-MCP-4 — Low — speculative — Service-limit checker does not inspect bind/mount unit properties or specifier/env paths

Evidence: `limits.rs:176-201` `show()` fetches a fixed property list —
`BindPaths`/`BindReadOnlyPaths`/`TemporaryFileSystem`/`MountImages` are absent;
`paths_in()` (`limits.rs:565-586`) extracts literal absolute paths only, so `%h`/`%S`
specifiers and `$VAR` path prefixes in Exec lines extract nothing (walking a
nonexistent literal component returns Ok at `limits.rs:628-637`).

Impact: a (necessarily unusual) stock/third-party root service that execs from a
bind-mounted or specifier-expanded user-writable path would pass `not_the_callers`.
No such unit was identified on the shipped image; this is a completeness gap in an
otherwise thorough checker (conflicts, `Also=`, `+`/`!` prefixes, aliases, templates,
transient units are all handled).

Fix: add the bind/mount properties to the inspected set and refuse services whose exec
lines contain unexpanded `%`/`$` path components.

## EMBER-WEB-6 — Low — confirmed-by-code — recweb launches `sudo` by bare name via PATH

Evidence: `tools/recweb/src/admin.rs:62` `PathBuf::from("sudo")` vs `signin.rs:236-244`
(absolutes for `su`, bare fallback) and recmcp's `ops::tool()` absolutes
(`ops.rs:900-921`). The systemd unit sets no `Environment=PATH`, so the default service
PATH (incl. `/usr/local/bin`) applies.

Impact: only matters if a PATH directory becomes writable by a non-root account; the
server normally runs as `recweb` under systemd. Inconsistent with the codebase's own
rule that spawned programs come from fixed folders.

Fix: resolve sudo through the same absolute-folder helper.

## EMBER-MCP-5 — Info — confirmed-by-code — Grants can last 10 years or until removed

Evidence: `grant.rs:45-46` (`LONGEST_TIME` = 10 years), `:430-435`
(`--for`/`--until-removed`), default 8 h (`:44`). The operator must run sudo in a
terminal and the duration is printed at grant time (`grant.rs:676-701`).

Impact: a forgotten `--until-removed` grant plus EMBER-MCP-1 is a permanent standing
root-equivalent for the account. Revocation itself is sound (helper re-reads the grant
per request, `helper.rs:433-441`; `allow none` removes grant then rule and fsyncs,
`grant.rs:729-754`).

Fix: cap `--for` at e.g. 30 d unless an explicit extra flag is given; surface active
grants in `system` (already done) and in the install/login motd.

## EMBER-DOC-1 — Low — confirmed-by-code — Stale security decisions in REQUIREMENTS/gate comments contradict shipped behaviour

Evidence: `tools/recweb/REQUIREMENTS.md:247-250` (decision 2026-12-14: "Port 9090 is
open on a fresh EmberOS… lets it in beside ssh") vs shipped closed-by-default
(`recipes/firewall.rhai:60-70`, gate test above) and 1.2 notes. `REQUIREMENTS.md:126-131`
"Sign-in was broken at draft time… No image ships recweb yet" is a historical note left
in the present tense. `testing/gate.toml:36-39` still lists "port 9090 open on a fresh
system" as wanted work. Limits-file entries `recmcp-unverified` /
`web-console-unverified` are marked `fixed_in emberos 1.2` while the behaviours they
describe (9090 open in public zone; recmcp untested) are only half-addressed by 1.2
(EMBER-WEB-2).

Impact: an operator or auditor reading REQUIREMENTS will enable the wrong firewall
posture and over-trust test coverage.

Fix: supersede decision 2 explicitly (closed by default, decided again for 1.2), date
the "broken at draft time" note as closed, and refresh the gate.toml wish-list.

## EMBER-MCP-6 — Info — confirmed-by-code — `recmcp connect` auto-executes discovered agent binaries and is triggered by any /usr/bin change

Evidence: user path unit watches `/usr/bin` among others
(`tools/recmcp/system/usr/lib/systemd/user/recmcp-connect.path`, shipped in artifact);
`connect.rs:521-530` finds binaries in user-writable dirs first (`~/.local/bin`,
Recipe profile bin), `:964-978` probes `opencode --version`, `:782-847` runs the
program's own `mcp add/remove` commands, all as the user, at login and on folder
changes, with no per-program consent beyond the documented opt-outs.

Impact: bounded by same-user privilege (the planter already had code exec as that
user), but merely *installing* an agent program silently grants it an MCP server with
system-changing tools, and any package touching `/usr/bin` re-triggers execution of
whatever `claude`/`opencode` resolves first. Config rewriting itself is careful
(`connect.rs:1082-1178`: symlink-to-own-file only, mode preserved, atomic rename,
change-retry).

Fix: prefer system/Recipe locations over user-writable ones when executing; log one
journal line per program actually connected (the unit is `--quiet`).

---

## Verified correct

recweb transport & auth:
- Not-root enforced (`mod.rs:252-257`, `session.rs:848-853`); dedicated `recweb` user,
  nologin, `/var/lib/recweb` 0700; TLS key written 0600 (`tls.rs:102-103`); a
  foreign/admin cert is reported, never replaced (`tls.rs:49-73`), and only certs
  bearing recweb's own O= string are remade (`tls.rs:27,45`). rustls 0.23 with
  `tls12` feature (TLS 1.2 floor), plain HTTP on the TLS port only redirects
  (`mod.rs:558,572-588`).
- Sign-in is prompt-gated `su` from the unprivileged account: password written only
  after `Password: ` seen on stderr, refused if re-prompted, hello-before-prompt =
  no-password account refused (`session.rs:461-528`, `signin.rs:158-186`); helper
  hello uid/user/root cross-checked at both sign-in (`signin.rs:176-186`) and admin
  elevation (`admin.rs:80-89`). The historical root-`su` bypass in REQUIREMENTS is
  genuinely gone. Password size/newline limits (`session.rs:66-70`); valid_name
  blocks option injection (`signin.rs:56-64`); 4 s uniform refusals; per-source/
  per-account concurrency caps (`signin.rs:16-22,30-39`).
- Sessions: 256-bit `/dev/urandom` tokens (`session.rs:55-64`), `HttpOnly;
  SameSite=Strict; Secure` on TLS (`api.rs:195-207`), 12 h expiry enforced on lookup
  and by housekeeping (`mod.rs:166-195,659-669`), sign-in rotates out the previous
  session (`api.rs:242-249`), sign-out clears cookie and kills helper.
- CSRF: every POST and the WebSocket must carry `Origin` == `Host`
  (`api.rs:57-68,441-453`); method is pinned per path before auth (`api.rs:47-55`);
  GET ops are read-only rows of the ops table; loopback HTTP additionally allowlists
  Host (`api.rs:425-438, mod.rs:263`) — DNS rebinding to a loopback instance fails.
- HTTP parser bounds: 8 KiB line, 16 KiB headers, 128 KiB body, chunked refused,
  duplicate Host/Origin/Content-Length refused, control chars refused
  (`http.rs:69-197`); header/body/reply deadlines 15 s/30 s/120 s, 256 connections
  total and 64 per /64 (`mod.rs:30-39,509-526`), keep-alive capped at 128
  (`mod.rs:617`); WebSocket frames must be masked, ≤1 MiB (`sockets.rs:19,272-322`).
- Headers/CSP on every reply incl. SSE: `default-src 'none'; script-src 'self';
  …frame-ancestors 'none'` (`http.rs:251-255,330-346`); API responses `no-store`.
- File serving is an embedded exact-match allowlist (`assets.rs:34-150`); no
  filesystem path is ever served — no traversal surface.
- Terminal: opened only in the person's helper (never the admin helper)
  (`sockets.rs:76-87` → `session.rs:1244-1303`), login shell `-l` in home, size
  clamped, admin access explicitly does not reach it (matches REQ-4).
- No `innerHTML`/`eval` in first-party web code (text-node DOM only,
  `tools/recmcp/web/kit/dom.js:1`); run/log output cannot become script.

Command construction & privilege paths:
- All operations build argv arrays; programs resolved from fixed absolute folders,
  never inherited PATH (`ops.rs:900-921`); `--` before units (`ops/system.rs:430-434`);
  unit/action/zone/port/address/name validators (`ops/system.rs:224-310`,
  `ops.rs:493-560`); unknown arguments rejected (`ops.rs:306-315`).
- recmcp root helper: sudo rule pins the single argument in C-sudo semantics (man
  sudoers: specified args must match; sudo-rs behaviour needs-runtime but the Ember
  gate scenario `recmcp-one-root` exercised `allow change` end-to-end); grant files
  root-owned `O_NOFOLLOW`, uid+name+schema bound, clock-setback invalidates
  (`grant.rs:139-205`); execution moves to a `systemd-run` unit with `env_clear`
  (`helper.rs:335-396`) so the caller cannot stop it mid-change; TABLE is a strict
  whitelist incl. arg whitelist and `place=everyone` (`helper.rs:67-97,168-221`);
  `services.do` limits (aliases/templates/transient/firewalld/lockout-adjacent units,
  along-graph, caller-writability of every path a service uses) and
  `settings-reset` allowlist are thorough (`limits.rs:71-335,699-880`);
  `only_roots_recipes` refuses installs while any recipe source/recorded path is
  non-root-owned (`helper.rs:744-845`); `stop_own` checks grant + owner
  (`helper.rs:703-717`).
- recweb admin elevation uses `sudo -k -S` with the same prompt-gating
  (`admin.rs:34-90`); person helper refuses to forward root ops without it
  (`session.rs:998-1003`); both helpers set `PR_SET_DUMPABLE=0` so same-uid programs
  cannot ptrace the pipe to root's helper (`main.rs:13-26` — this closes the hole
  REQUIREMENTS:98-101 records finding).
- recmcp server: stdio only — no listener in the binary (no TcpListener in
  `tools/recmcp/src`); `settle()` strips environment to proxies + `--pass-env`,
  closes inherited fds ≥3, dup2s stdio to /dev/null+stderr so children cannot speak
  MCP (`account.rs:196-228`, `mcp.rs:175-195`); 1 MiB line cap, 64-call cap
  (`mcp.rs:54-64`); container build drops root→`acorn` with capabilities verified
  gone (`account.rs:36-173`); system build refuses to serve as root (`main.rs:124-127`).
- The question: only `ask::need` can mint `Allowed` (`ask.rs:3-5,235-383`);
  requestState is HMAC-sealed over tool+args+op+approvals+words, single-use, 10 min
  on CLOCK_BOOTTIME (`ask.rs:651-798`); passes are HMAC-stored, 1 h, process-bound,
  agent-only (`ask.rs:65-69,765-797`); questions capped at 2 KB with invisible
  characters spelled out (`ask.rs:567-597`, `clean.rs:145-184`); silence and
  unreadable answers are "no" (`ask.rs:81-93,617-632`).
- Prompt-injection hygiene: stranger text is escape-stripped and quoted between
  random-mark lines (`clean.rs:40-58,66-109`); container `read_file`/`write_file`
  walk paths by fd with `O_NOFOLLOW`, never write through links, and require
  `expect_sha256` to replace (`ops/container.rs:619-641,714-775,1063-1156`).
  On the system build `run_command`/`write_file`/`read_file` do not exist
  (`#[cfg(not(feature = "system"))]`, `tools.rs:765-817`; SURFACE sets exclude
  container ops, `main.rs:21-30`) — matches `docs/gaps.md`.
- No model calls: `tools/recmcp/Cargo.toml` deps are anyhow/clap/hmac/libc/serde/
  sha2/toml — no HTTP client; nothing in the binary can reach a model API. Artifact
  `/etc/codex/config.toml` registers `ember` server only.
- Artifact facts: shipped `recmcp` is the system-feature build (root-helper/allow
  strings present); ports: recweb NOT in base (installed by `web-console` group,
  sha256-pinned `e8a5cd3e…` present in `parts-server.tar.zst` objects and matching
  `recipes/web-console.rhai:61`); the four `data/` unit files inside the prebuilt
  archive are byte-identical to `tools/recweb/data/`; firewall public zone leaves
  9090 closed and the gate asserts it. `recmcp-one-root` passed on Ember mutable in
  the release gate report.
