# EmberOS 1.2 serial 3 — Auditor 20: adversarial red-team chains & operational resilience

Date: 2026-12-21. Target: `/home/vince/Projects/lev-wt/final` @ `4daac15f`
(release built from `c0f734b9`), published folder
`.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`, gate reports
`20261221T092554Z-c0f734b9508b` / `20261221T123018Z-6a57d389524d`.
Method: read-only inspection synthesizing auditors 01–19, with key links
re-verified in source/artifacts (`rg`/`read`, RPM `auditd.conf` extraction
to stdout, `release.json` parsing). No builds, boots, installs, or key reads.
Disclosed limits (no root key, plain signer, no MAC, Secure Boot off,
VM-only) are treated as known root causes; findings below target the
*undisclosed chain consequences* and missing mitigations, cross-referencing
the owning auditor's ID.

## EMBER-CHAIN-1 — Release-key compromise → signed hostile update → irrevocable fleet-wide root
- Severity: High (Critical impact) · Confidence: confirmed-by-code/artifact
- Evidence:
  - Only trust anchor shipped: `release.json` `keys:[{name:"2026-11",role:"release"}]`
    (single entry, artifact parsed) and one file `usr/share/levitate/release-keys/2026-11.pub`
    in `rootfs-source` (verified by `find`). No `*.root.pub` anywhere:
    `SECURITY.md:36,49` "There is no root key yet… Systems on 1.1 and 1.2 carry no root key".
  - Private half is a plain file: `docs/release-keys.md:13,24,80-86`
    (`~/.config/levitate/release.key`, `--allow-plain-key` in publish runbook
    `docs/release-runbook.md:182-199`). Any process/agent able to read the
    builder/owner account gets the fleet key (cf. 18 EMBER-CRYPTO-1, disclosed).
  - Revocation cannot work: only a root key may sign `revoked.json`
    (`tools/recupdate/src/trust.rs:290-304`), and with no root key the code sets
    `checked=true` (`trust.rs:376-381`) surfaced as `"revocations":"checked"`
    (`tools/recupdate/src/check.rs:304`) — false assurance to JSON/GUI consumers (01-2).
  - Freshness is warn-only (`trust.rs:521,573-663` per 18-9; channel `expires:2027-02-04`
    in artifact `stable.json`): a compromised/MITM channel can *freeze* hosts on an
    old signed serial indefinitely, never refusing.
  - Live test override in root paths: `keys_dir()` honours `RECUPDATE_KEYS_DIR`
    env (`tools/recupdate/src/trust.rs:84-86`) — any root-context caller/agent that
    sets it silently swaps the trust anchor (01-5).
  - Privileged writer does not re-verify: `recipe --system apply-release` checks
    only SHA-256 vs the folder's own `release.json` (`tools/recipe/src/release.rs:190-223`,
    `cli.rs:425` "signature is checked by the caller"). A forged self-consistent
    folder passed directly (the CLI's own `--root /mnt` example) installs unsigned (12-4).
  - Builder laundering variant: prebuilt downloads verify only against their own
    manifest (`distro/builder/os-recipes/prebuilt-fetch.rhai:31-37`; `manifest.key`
    equality at `prebuilt.rs:414`), while "signed = exact" is a comment, not enforced
    (`prebuilt.rs:19-21`). Compromised `LevitateOS/prebuilt` → arbitrary binaries
    then signed as gospel (12-5, needs-runtime whether serial 3 used downloads).
- Impact / chain: read plain key (phished owner/agent shell, stolen builder) →
  sign hostile `release.json`+base → every EmberOS host accepts via `recupdate`/`recab update` →
  persistence in signed base (units, `/etc`, kernel) → **no withdrawal is possible** on 1.2
  (no root key), freeze prevents even seeing a fix, `check` still says "checked".
  Recovery = reinstall every host from new media with a new key — undisclosed as the
  compromise runbook. A second, independent root path needs no key at all: direct
  `apply-release` of a forged folder by any root/agent script.
- Fix: ship an offline root key *now* (even if unused), emit `revocations:"no-root-key"`
  instead of `"checked"`, refuse `RECUPDATE_KEYS_DIR` in non-test builds, verify
  `release.json.sig` inside `apply-release`, make signed builds require `--exact`
  (fail on `Origin::Downloaded`), and publish a key-compromise reinstall runbook in limits.

## EMBER-CHAIN-2 — Malicious/compromised Recipe (index, Ginux build, or payload) → exfiltration + persistence that survives A/B rollback
- Severity: High · Confidence: confirmed-by-code
- Evidence:
  - Unsigned index is the trust root: `docs/recipe-sources.md:309,359` "Whoever controls
    the address controls the index. The index is not signed"; `fetch_index()` parses
    with no signature check (`tools/recipe/src/sources.rs:459-473`), `refresh()` only
    checks source-name equality (`:711-723`), official source is mutable branch
    `LevitateOS/recipes@master` over HTTPS (`runtime.rs:19`). Install/update fetches a
    *fresh* index then trusts its SHA-256s (`sources.rs:930-970`) (12-1).
  - No human gate by default: no `--approve` ⇒ "every recipe may run"
    (`tools/recipe/src/approval.rs:26-42`); `--approve` is *refused* for `--system`
    (`tools/recipe/src/bin/recipe/system_route.rs:2396-2397`). NEEDS-expansion is
    reported only by read-only `updates`, never gated on install (12-6).
  - Ginux builds exfiltrate by port: "A Ginux run's domain admits outbound TCP to any
    address on a granted port" (`tools/recipe/src/helpers/acquire/net.rs:6-9`);
    per-address endpoints/byte caps are "Not rendered" (`tools/recipe/src/inputs/config.rs:18-21`).
    Any recipe declaring `:443` can send staging secrets to `attacker:443`.
  - Payloads unverified beyond the (attacker-controlled) pin: RPM signatures skipped,
    "package authenticity is the recipe's pinned SHA256" (`tools/recipe/src/helpers/rpm_package.rs:1-5`).
  - Sysusers mint privileged identities without running code: `create_avoiding()`
    (`tools/recipe/src/accounts.rs:155,226-260`) accepts explicit `uid 0` for new names /
    duplicate ids / `m … wheel` lines (12-8, defense-in-depth).
  - Persistence survives rollback: A/B shares `/etc` overlay upper on `/var`
    (`tools/recinit/README.md:99-100`; `tools/recinit/templates/init_installed.template:725,758`)
    and shared `/var`STATE (`init_installed.template:421-466`). Prepare-level installs
    write accounts into shared `/etc` and files into `/var` in *both* roots
    (`tools/recmcp/src/grant.rs:877-891` admitted; 08 EMBER-MAC-5). Rolling back to the
    previous root therefore keeps the attacker's account/unit/config.
- Impact / chain: compromise `recipes` repo (or add a source — keeper shown only *after*
  adding, `commands.rs:2894-2902`) → `recipe install/update NAME` (no prompt) → Ginux
  build tool exfils to any `:443` host → payload installed and later run *unconfined* as
  the user/agent (catalog holders: `claude-code`/`codex`/`opencode` credential stores) →
  `--system` variant writes units/accounts into the other root *and* shared `/etc`/`/var` →
  `recab` rollback, the product's headline safety story, does not remove it.
  Bounded (§Verified) only for release-carrying roots' *system groups*, not user
  packages or non-release system installs.
- Fix: sign `index.json` with a key pinned in shipped `levitate.toml`; render pinned-IP
  network grants into Ginux or netns+nft accounting; verify RPM/APK signatures on-target;
  require digest approval for remote installs and a system-plan approval (digests+NEEDS
  deltas) instead of refusing `--approve`; refuse sysusers `uid 0`/duplicate/`wheel` without
  explicit ack; document that A/B rollback does not undo shared-`/etc`/`/var` writes.

## EMBER-CHAIN-3 — Compromised/low-trust process as the agent user → recmcp root helper → persistent root (agent-with-root abuse)
- Severity: High · Confidence: confirmed-by-code
- Evidence:
  - Grant is per-UID, sudo NOPASSWD: `{name} ALL=(root) NOPASSWD: NOSETENV: {recmcp} root-helper`
    (`tools/recmcp/src/grant.rs:640-669`), default 8h but `--for` up to 10 years
    (`grant.rs:44-46,472`) or `--until-removed` (never expires).
  - Human gate is caller-supplied and ignored: "Whoever sends the request may be anybody
    who runs as that account… `by` and `confirmed_by` … decide nothing"
    (`tools/recmcp/src/helper.rs:15-20`); helper only checks `confirmed_by ∈ {None,person,host}`
    (`helper.rs:492-503`). README admits: "every program of that account can use the grant"
    (`tools/recmcp/README.md:133`) — contradicting person-facing "question is the limit" text (11-1).
  - Digests dropped between question and execution: `Do` carries only `{op,args,by,confirmed_by}`;
    helper re-prepares with `approvals: Vec::new()` (`helper.rs:504-511`) despite README
    promising `--approve NAME=DIGEST` prevents changed recipes running (11-2 TOCTOU).
  - Direct root ops without question: `recipes.put` (arbitrary recipe into system store),
    `recipe.install place=everyone`, `recab.boot-other`+restart (`helper.rs:67-91,494-533` table).
    On mutable installs the install lands in the running system immediately.
  - Auto-trigger variant: `recmcp connect` watches `/usr/bin` and auto-executes discovered
    agent binaries (`~/.local/bin` first) running their `mcp add/remove` — merely installing
    a package touching `/usr/bin` re-executes whatever resolves as `claude`/`opencode` (11-6).
  - Root can erase the trail afterwards: audit has no `-e 2` immutable rule, `-f 1` fail-open
    (`distro/builder/os-recipes/audit-rules.rhai:11-34`; verified no `-e 2` appended),
    logs local-only (`distribute_network = no` in shipped `auditd.conf`, RPM-verified below).
- Impact / chain: prompt-injection via web page/recipe/README, malicious editor/browser/MCP
  plugin, or any tool sharing the agent UID (the normal deployment: one account runs the
  harness, shells, and tools) → calls `root-helper` directly with forged `confirmed_by:"person"`
  → installs attacker recipe/account/SSH key into other root + shared `/etc` → reboot-other
  (or immediate on mutable) → persistence survives rollback; then `auditctl -D`/log truncation
  erases evidence. The chat question the owner answered minutes earlier and a *changed* recipe
  are indistinguishable to the helper (digest TOCTOU). A forgotten `--until-removed` grant
  makes this standing.
- Fix: bind grants to a specific agent binary digest + parent/session, carry approval digests
  *into* the helper unit and verify at execution, cap `--for` (e.g. 30d), refuse `recipes.put`
  via direct helper without a fresh signed question token, remove `/usr/bin`-watch auto-exec
  (require per-program consent at connect time), add `-e 2` (CHAIN-8).

## EMBER-CHAIN-4 — Network → admin root (or permanent admin lockout): recweb/SSH password surface behind one firewall
- Severity: High (root path needs-runtime) / Medium (lockout) · Confidence: confirmed-by-code/artifact
- Evidence:
  - SSH password auth permanently on: `PasswordAuthentication yes`, `PermitRootLogin prohibit-password`
    (`distro/builder/os-recipes/rpm-effects.rhai:163-173`, shipped `10-hardening.conf`); no
    key-only path, forwarding/GSSAPI left at upstream defaults (10-4). Installer root passwords
    have no quality gate (TUI/recsetup accept any non-empty; `pam_pwquality … local_users_only`
    with no `enforce_for_root`, `rpm-effects.rhai:149`) — wheel-user password is the sudo secret (07-1, 18-5).
  - recweb listens on wildcard, firewall is sole barrier: `ListenStream=9090` no bind address
    (`tools/recweb/data/recweb.socket:6`), socket-enabled at boot (`recipes/web-console.rhai:98-105`),
    service explicitly unsandboxed (`tools/recweb/data/recweb.service:18-26` forbids
    `NoNewPrivileges/ProtectSystem/PrivateTmp/SystemCallFilter…`), brokers passwords via
    `su`/`sudo` (`tools/recweb/src/server/signin.rs:91,133`; `admin.rs:62` launches `sudo` by
    bare PATH name). Self-signed cert for hostname+all interface IPs, no HSTS (11-5) trains
    click-through → LAN MITM harvests the same password.
  - Barrier is brittle: docs tell admins `firewall-cmd --zone=trusted --add-port=9090/tcp`
    (`docs/content/src/content/01-getting-started/07-post-installation.ts:29`;
    `--add-service=recweb` in `05-emberos.ts:51`) but shipped `trusted.xml` is `target="ACCEPT"`
    (all connections accepted, 10-1) — following docs either does nothing (interface not in
    trusted zone) or opens *everything*. Stopping/removing firewalld exposes the wildcard
    socket (recweb group `deps=[]`, neither depends on the other, `web-console.rhai:53-55`).
    9090 closure is only proven on fresh installs; 1.1→1.2 update path (both modes) has no
    firewall assertion (10-3) — a carried-over open zone survives the "closed by default" claim.
  - Faillock dual-use: `deny=5 unlock_time=900` in `preauth/authfail/authsucc`
    (`rpm-effects.rhai:137-145`) applies via `system-auth` to SSH, console, sudo *and* recweb's
    `su` — a remote attacker needs only 5 bad tries (recweb also enumerates account
    existence/state in distinct refusals, 11-3) to lock the admin account for 15 min,
    repeatable indefinitely; README claims recweb "never locks" (`tools/recweb/README.md:46-48`,
    false on shipped PAM, 11-1). Locked root (`!`) also silently defeats intended key-only
    root SSH under `prohibit-password` (07-10).
- Impact / chain: (a) LAN/Internet attacker → reach 9090 (firewall died, updated system kept
  1.1's open zone, or admin followed trusted-zone docs) → MITM/phish self-signed cert or
  brute-force weak wheel password (rate-limited only by faillock, which locks the owner too)
  → recweb sign-in → sudo/admin helper → root without ever touching SSH. Parser-bug → code
  exec as unsandboxed `recweb` is the same door (needs-runtime). (b) No credentials needed:
  5 failures/15 min via SSH or recweb keeps the sole admin locked out forever — on a headless
  server the only recovery is console/serial physical access.
- Fix: bind recweb socket to loopback by default (SSH-tunnel primary path), never document
  `trusted` zone opening; verify 9090 closed *after update* in gate; make `authentication`
  key-only after first key enrolment; exempt pubkey auth from faillock `account` lockout or
  add per-source exponential delay + alert; resolve `sudo` by absolute path; add `enforce_for_root`.

## EMBER-CHAIN-5 — ESP write access (physical or any root/code-exec foothold) → fake LUKS prompt → passphrase + disk.key → permanent data compromise
- Severity: High · Confidence: confirmed-by-code/artifact (physical-access prerequisite)
- Evidence:
  - Installed boot chain unsigned: entries are plain `linux /<dir>/vmlinuz` + `initrd /<dir>/initramfs.img`
    (`tools/recab/src/entry.rs:189-228`); Secure Boot off disclosed, but LUKS consequence is not
    in Ember notes/limits (16-7, 18-3). Encryption is preselected (`encrypt:true` TUI default, 18-3).
  - Passphrase is typed into ESP-resident initramfs: `open_luks … prompt` for root
    (`tools/recinit/templates/init_installed.template:324-332`) and `/var` fallback (`:441-447`);
    `ask_passphrase` runs on consoles incl. serial (`:92-98,127-147`). A replaced initramfs
    showing the identical prompt captures passphrase/recovery key on next boot (05-4).
  - Disk key makes one capture permanent: slot-2 key (`--key-slot 2`, `init_installed.template:83`),
    stored plaintext root-only at `usr/lib/recab/disk.key` in *both* roots, opens `/var` and the
    other root automatically (`:444,859`); passphrase rotation rotates only slot 0/1 and
    *does not revoke* disk.key (18-4). Installer secret files are briefly world-readable
    before chmod (`tools/recpart/src/passphrase.rs:300-337`, 18-7) — live-medium local user race.
  - Pre-lock code execution from the root itself: `repair_modes` remounts root RW and chroots
    the *root's own* `recipe --system --root / repair-modes` before the A/B lock
    (`init_installed.template:380-407,411-413`) with existence checks only — a tampered/old
    root's binary runs as initramfs root with access to ESP, block devices, and `disk.key` (05-6).
  - One-token downgrade persists: `module.sig_enforce=0` skips *both* sig-enforce and kexec-disable
    (`init_installed.template:261-279`); enforcement writes are warnings only, kernel default off
    (`CONFIG_MODULE_SIG_FORCE` unset, `_shared/kconfig:610-617`) (05-1/2, 06-1).
  - Unauthenticated emergency shell is the flip side: default-entry failure drops to root `busybox sh`
    with no password (`init_installed.template:175-188`), incl. serial console (05-3).
- Impact / chain: brief physical access (datacenter, hotel, stolen-and-returned disk) or any
  foothold that can write the FAT ESP (any root compromise, malicious other-OS dual-boot,
  CHAIN-3 agent) → swap initramfs for a passphrase-logging variant (or add `module.sig_enforce=0`
  + unsigned module) → victim boots, types LUKS passphrase → attacker decrypts root+`/var`+other
  root forever (disk.key slot 2 survives passphrase change). No Secure Boot/UKI/hash on installed
  entries means nothing detects the swap; `recab` health checks only test *existence* of boot
  files (02-3), and plain updates never inspect the tailored initramfs (02-4).
- Fix: signed UKI/Secure Boot path for installed entries (even with user-enrolled key),
  hash-pin kernel+initramfs in entries, rotate disk.key with passphrase (`recab passphrase`
  must replace slot 2 or disclose it cannot), verify `repair-modes` binary against receipt
  hash or drop the chroot-exec, authenticate emergency shell (or default to reboot + menu pick),
  fix recpart create-then-chmod ordering.

## EMBER-CHAIN-6 — Power loss / disk-full / bad kernel → bricked or silently downgraded server (A/B windows + mutable no-trial)
- Severity: High (mutable) / Medium (A/B) · Confidence: confirmed-by-code, needs-runtime (torn outcomes)
- Evidence:
  - A/B shared ESP is FAT non-atomic: temp+rename "not guaranteed atomic", `sync_dir EINVAL`=success
    (`tools/recstrap/target-root/src/lib.rs:498-540`); no power-cut scenario for `copy/update/make-default`
    exists (only mutable `recipe install jq` cut, `interrupted_change.rs:1-11`) (02-1).
  - Crash window in `make_default`: step1 strips trial from booted root, step2 changes default,
    step3 trials the other (`tools/recab/src/boot.rs:410-433`). Crash after step1 leaves the
    *default* carrying `rd.emergency=reboot`; init `fail()` then `reboot -f` loops forever with
    no shell (`init_installed.template:175-188`) — repair needs a successful next boot (02-2).
  - Corrupt `.previous` loader wedges every boot: `ensure_entries` bails if `.previous` is not
    systemd-boot (`tools/recboot/src/firmware.rs:245-256`); refresh can copy an unparsable main
    loader *into* `.previous` (`loader.rs:445-459`) making failure permanent, error names no remedy (02-6).
  - Orphans accumulate: interrupted writes strand `.*.tmp-*`/`*.tailored` on ESP, nothing sweeps
    them, space error misdirects to deleting kernel dirs (02-9). Hung lock holder wedges waiters
    forever (`tools/recab/src/target.rs:213-225` blocking `flock`, ignores `--stop-on-stdin-close`) (02-12).
  - Mutable is strictly worse: new kernel becomes permanent `LoaderEntryDefault` *before first boot*,
    no `boot-counter`/one-shot trial (`tools/recupdate/src/boot.rs:459-484`; contrast recab one-shot),
    intent cleared + "done" reported before any reboot (`apply.rs:421-444`); if operator manually
    picks previous entry, serial compare (`apply.rs:341-352`) reports "up to date" forever (03-1).
  - Mutable apply replaces the *running* base live, no service restart/restart-pending record
    (03-4), no disk-space preflight (cache 583MB + staging + journal peak on 8GiB-min root;
    ESP write has no room check; fetched cache retained after success, `segments/` never pruned) (03-3).
    Power loss mid-commit leaves mixed old/new root booting old kernel; recovery assumes the
    half-updated system still boots to run `recupdate apply` again, or untested ISO `recover` (03-2).
  - Silent hardening downgrade on update: fresh installs get `audit=1 lockdown=integrity`
    (`tools/recstrap/src/bin/recsetup/plan.rs:924-941`) but updates preserve old options silently
    (`tools/recab/src/boot.rs:653-682`; `tools/recupdate/src/boot.rs:432-437`) — disclosed only as
    manual ESP editing in release notes (02-11, 04-12). `before-<serial>` snapshot is not crash-faithful
    (no per-file sync, `tools/recab/src/settings.rs:440-464,585-635`) (02-8).
- Impact / chain: power cut during update (the exact event A/B exists for) → torn FAT / trial-flag
  loop / corrupt `.previous` / ESP full of orphans → headless server reboot-loops or degrades every
  boot; on mutable, a kernel that fails only on real hardware (VM-only gate) leaves no automatic
  fallback and a release record lying that the new serial is installed. Repeated interruptions
  compound: each strands ESP/cache space, shrinking headroom for the recovery attempt itself.
  Successful-but-unhardened updates then feed CHAIN-4/5/8 (no audit, no lockdown).
- Fix: power-cut scenarios at each recab/recupdate step (gate), boot-counting trial for mutable
  (promote only after proven boot, `check` compares booted/default vs serial), make-default
  crash-safe (init refuses reboot-loop when it is the default), treat corrupt `.previous` as
  absent, sweep ESP orphans under lock, poll lock with stop-check/timeout, space preflight
  (archives+staging+ESP) before fetch, apply profile default boot options on update with a note.

## EMBER-CHAIN-7 — Local unprivileged user/service compromise → root: unrestricted kernel surface, no MAC, passwordless guards
- Severity: Medium · Confidence: confirmed-by-code (surface), needs-runtime (exploit)
- Evidence:
  - No sysctl restricts unprivileged users: no shipped `unprivileged_userns_clone`/`io_uring`/
    `perf_event_paranoid`/`kptr_restrict` anywhere (verified `rg` over builder+variants: only a
    kconfig comment at `_shared/kconfig:629`); posture "entirely inherited upstream default" (10-7, 06-3).
    Production kernel carries broad debug/tracing (06-6); SELinux compiled permissive-develop
    with no policy installed (disclosed `no-mac`) and LSM selection unpinned from defconfig (06-4/7, 08-7).
  - Most services unsandboxed: builder adds zero `ProtectSystem/NoNewPrivileges/PrivateTmp/
    SystemCallFilter` drop-ins for own/upstream services (08-1); recweb explicitly none (CHAIN-4).
  - Wheel-adjacent passwordless root helpers expand the trusted set: Recipe/Ginux guard
    `%wheel ALL=(root) NOPASSWD: …recipe-ginux-guard *` (`tools/recipe/data/sudoers-recipe-ginux:24`,
    shipped via `install-tools.rhai:193`), all users' workloads share host uid 65534, no per-user
    caps, guard passes caller-named paths (`runtime-limits.md:167-230`) (08-3). Any wheel member
    (or process as one) gets a root helper whose sandbox shape is the only boundary.
  - sudo stack drift: sudo-rs runs Rocky's C-sudo sudoers with duplicated wheel rule, untested
    semantic drift (07-9, 17-6) — a rule parsed differently than intended widens who gets root.
- Impact / chain: compromise of any daemon/user process (CHAIN-4 recweb bug, CHAIN-2 payload,
  ordinary service RCE) → no MAC/sandbox to contain it → kernel attack via userns/io_uring/perf
  (the classic local-priv-esc surface, unmonitored: audit `root_exec` misses non-login execs, 09-2)
  → root. For wheel-adjacent accounts the guard path is shorter: any process as a wheel user
  invokes the NOPASSWD guard/agent helper without a password prompt. This chain is *enabling*
  for CHAIN-3/5 rather than standalone — severity capped Medium until a concrete CVE/surface proof.
- Fix: ship `/etc/sysctl.d` server profile (`kernel.unprivileged_userns_clone=0` or scoped,
  `kernel.io_uring_disabled=2` for services, `perf_event_paranoid=3`, `kptr_restrict=2`,
  `net.ipv4.ip_forward=0`, redirect/source-route off) and assert it in gate; pin LSM list in
  kconfig; add systemd sandbox drop-ins to sshd/recweb/recmcp-helpers where compatible;
  per-user Ginux host uids/caps or remove wheel NOPASSWD for non-admin service accounts.

## EMBER-CHAIN-8 — DoS & evidence destruction: audit flood/rotate/suspend, disk fill, hung-server with no watchdog/BMC recovery
- Severity: Medium · Confidence: confirmed-by-code/artifact (RPM-verified `auditd.conf`)
- Evidence:
  - Audit volume is tiny and self-destructing: shipped `auditd.conf` (Rocky RPM 4.2.1-3.el10,
    extracted to stdout: `max_log_file=8 num_logs=5 max_log_file_action=ROTATE space_left=75
    admin_space_left=50 admin_space_left_action=SUSPEND disk_full_action=SUSPEND overflow_action=SYSLOG`),
    builder never edits it (`rg auditd.conf distro/builder/os-recipes/` → presence checks only
    at `rpm-effects.rhai:278`, `audit-rules.rhai:40`). ~40MB of innocuous audited events
    (SSH failures, `sudo` loops, watched-file writes) rotates away the real intrusion (09-4).
  - Fill shared `/var` to <50MB free → audit SUSPENDs while system keeps running; audited syscalls
    sleep up to 60s (`--backlog_wait_time 60000`, `audit-rules.rhai:16`). `/var` also holds Recipe
    store + journal + update cache, so CHAIN-6 disk pressure and audit loss coincide.
  - Fail-open + blind spots: `-f 1` printk-only, no `-e 2` immutable (`audit-rules.rhai:11-34`);
    `root_exec` requires `auid>=1000` so systemd/timer/service-spawned root execs are unrecorded
    (`:32-33`); watches omit chrony/nsswitch/login.defs/modprobe/sysctl/`authorized_keys`/timers/
    `/var/log/audit` itself (09-2/3/10). Rule-load failure is a weak `Wants`, boot proceeds
    unaudited (09-5). Gate only greps the *file* contains `/etc/passwd` (`test-installed-boot.sh:58-62`,
    09-6) — none of this is detectable by the gate.
  - Disk-fill accelerants: Ginux/workload no per-user caps (CHAIN-7), Recipe free-space watchdog
    only cancels *runs* ≥2GiB/5% (`runtime-limits.md:53-55`), mutable update retains 583MB cache
    with no preflight (CHAIN-6), audit flood above, backup/restore nesting (CHAIN-9).
  - No hang recovery: kernel has `CONFIG_WATCHDOG=y`, `CONFIG_IPMI_WATCHDOG=m`
    (`distro/variants/_shared/kconfig:668,687-692`) but no userspace arms a watchdog and no
    `ipmitool`/freeipmi ships (verified `rg watchdog|IPMI` over tools/builder/recipes: only
    comments); lockup detectors don't panic; kexec disabled at boot and no crashkernel/kdump
    payload exists (19-6/13). Serial console hardcoded `ttyS0,115200n8` (`tools/recinit/src/live.rs:169`).
- Impact / chain: unauthenticated network noise (SSH failures once enabled) or a local user
  looping `sudo`/watched writes → audit rotates (evidence gone) then `/var` fills → audit SUSPENDs,
  updates/backups fail ENOSPC, audited syscalls stall — attacker with root (CHAIN-3) then acts
  with `-f 1` loss + unwatched paths (clock, sysctl, modprobe, SSH keys) and no off-box copy
  (`distribute_network=no`, plugins dir empty). Separately, a hung kernel/service on headless
  hardware waits forever: no watchdog reset, no BMC tooling to power-cycle remotely, serial may
  not even be the BMC SOL port — recovery is a physical visit, which with LUKS (CHAIN-10)
  means a console passphrase prompt.
- Fix: server `auditd.conf` (`keep_logs`, hundreds of MB, `space_left` alerting, deliberate
  `admin_space_left_action`), `-e 2` + remote forwarding option, second execve rule without
  auid floor + watches for persistence/time/tamper classes, loud rule-load failure +
  `auditctl -s/-l` + event-generation gate checks, per-user disk quotas, arm watchdog
  (`systemd` `RuntimeWatchdogSec=`) and ship BMC tooling or disclose physical-only recovery.

## EMBER-CHAIN-9 — Backup compromise → unrecoverable server: no schedule, broken headless mount, unverified checks, home-only scope
- Severity: Medium · Confidence: confirmed-by-code (+ prior scratch-run artifact evidence, 13-3)
- Evidence:
  - No system ships: recipe "does not ship the `recbackup` wrapper… no schedule, autostart,
    timer" (`recipes/backup.rhai:8-11,72`); docs are a manual retyped command with interactive
    password every run (`10-backup.ts:72-73,90,104-105`), no strength/file guidance beyond
    "write it down" (`:79`). Agent-over-SSH cannot answer the prompt → operators skip it,
    embed `RESTIC_PASSWORD=` in history/env, or share one weak passphrase (13-1/7).
  - Documented headless flow fails on default A/B: `mkdir -p /mnt/backup && mount LABEL=BACKUP /mnt/backup`
    (`10-backup.ts:57-60`) but `/mnt` is on the RO locked root, no mountpoint ships (13-2);
    ends "Unplug the disk afterwards" (`:83`) with no `sync`/`umount` — corrupts the only copy.
  - Verification theatre: restore then plain `restic check` (`:104-105`) is structural only;
    data integrity needs `--read-data` (binary's own help; 13-4). Backup includes its restore
    destination: excludes only `~/.cache`, restore target `~/Restored` (`:73,104`) → nested
    `Restored/Restored/…` growth each cycle (scratch-verified, 13-3).
  - Scope excludes the server: home only, "does not hold… accounts" (`10-backup.ts:21`) — shared
    `/etc` account/SSH-host-key/firewall/NM state and `/var/lib` service data have no documented
    path (13-6). Ordering trap: install backup (into other root) then `recab update` re-copies
    other root, discarding it before the "back up first" step (13-10).
  - Plaintext variant on same page: rclone `sync` of `~` (incl. `~/.ssh`) to a removable disk,
    "not… encrypted" (`:139-150`), while release text promises SFTP/cloud the docs never show (13-8).
- Impact / chain: attacker/agent with user/root access deletes or corrupts the mounted repo
  (writable by design, no immutability/offline rotation enforced) → operator discovers loss only
  during CHAIN-6/10 recovery, when `check` had passed structurally, the disk was unplugged mounted,
  and `/etc` identity was never backed up. Stolen backup disk + weak interactive passphrase =
  offline brute force of the whole home incl. SSH keys. Most likely outcome is simpler: never run.
- Fix: ship `recbackup` wrapper+timer (0600 password file outside `$HOME`, status/reminder) or
  disclose `backup-manual-only` limit and downgrade claims; fix mountpoint (pre-create or
  `/run/…`), add format/label + `sync && umount`, `--read-data-subset`, `--exclude ~/Restored`,
  single-file restore, Ember `/etc`+`/var` checklist + root repo, finish-and-unmount before updates,
  move rclone behind explicit plaintext warning; add Ember A/B+mutable backup scenario to gate (13-5).

## EMBER-CHAIN-10 — Admin-recovery deadlock: encrypted headless server, no TPM/network unlock, no header backup, recovery paths that fight each other
- Severity: Medium (needs-hardware for platform half) · Confidence: confirmed-by-code/artifact
- Evidence:
  - LUKS is preselected for a headless server with no TPM/network unlock wired: no
    `cryptenroll`/ tang/clevis anywhere (`rg TPM|tang|clevis tools/recpart,recstrap,recinit` →
    no hits); `/var` falls back to console passphrase prompt if disk.key fails
    (`init_installed.template:444-447`). Every reboot/power-cut (CHAIN-6/8) needs local console.
  - No LUKS header backup and no disk.key rotation path (04-7/8): damaged header = total loss,
    built-in advice in docs is `luksFormat`; slot-2 rotation has no supported command
    (documented live-medium procedure declined, design 13 D5 note in 18-4).
  - Encrypted update cells missing: encrypted A/B `recab update` not gate-tested, step 5 never
    verifies other root's disk.key (02-5); encrypted *mutable* refusal discovered only after base
    replaced (03-6). Corrupt other-root key → trial promotes, then every boot prompts `/var`.
  - Recovery shell vs security tradeoff undocumented as a pair: unauthenticated initramfs shell
    (CHAIN-5) is the documented repair path for the default root, while trial entries deliberately
    forbid it (`rd.emergency=reboot`) — fixing one by removing the shell bricks the other scenario.
  - Platform recovery absent: no BMC/IPMI userspace (CHAIN-8), watchdog never armed, crash capture
    impossible (kexec off, no crashkernel), serial hardcoded `ttyS0` (above), whole storage-controller
    classes not in kernel and root-on-RAID/LVM cannot boot (no md/LVM in installed initramfs)
    (19-1/4/5/6/13/14). Hardware records missing (disclosed `--allow-missing-hardware`); every
    gate cell is one virtio profile (19-8), so "boots on a server" is VM-evidence only.
  - Credential recovery loops: sshd off by default on fresh installs yet release notes say
    "log in … over SSH" (`emberos-1.2.json` install list; 04-13, 10-8); locked root `!` defeats
    key SSH (CHAIN-4); faillock locks the admin account (CHAIN-4); cloned disks duplicate
    machine-id/SSH host keys silently (`system-setup.sh:158-186`, 18-11) so recovery-by-clone
    creates impersonation confusion.
- Impact / chain: power cut → LUKS prompt with nobody local (or trial-flag loop, CHAIN-6) →
  remote admin has no BMC power-cycle, no network unlock, no SSH (off/locked/faillocked) →
  physical visit → initramfs shell *is* available but also available to any attacker who got
  there first (CHAIN-5) → if header/disk.key is the actual fault, no backup/rotation path exists
  and the "recovery" is `luksFormat` (data loss) or reinstall — which then loses `/etc` identity
  because backup is home-only (CHAIN-9). Each layer is survivable alone; composed on a headless
  encrypted server they are a deadlock.
- Fix: TPM-sealed or network (tang) unlock option for headless profiles (or warn loudly at
  install that reboot = local presence), `luksHeaderBackup` + disk.key rotation command,
  encrypted update gate cells (A/B+mutable, incl. wrong-disk.key), BMC/watchdog/serial-console
  configurability, hardware-record requirement for "production server" claim or explicit
  limit text, clone-identity regeneration warning, and a single documented recovery decision
  tree (shell vs reboot-loop vs header loss) tested end-to-end.

## Verified correct (chain-breaking controls that held)
- Signed-channel core works when the key is honest: `recupdate` verifies Ed25519
  (`tools/recupdate/src/trust.rs:245`) and hashes boot/base/parts against the *signed*
  manifest (serial-3 `release.json` hashes/sizes parsed; gate `update` passes from
  serials 1+2 in both modes, reports `20261221T092554Z/20261221T123018Z`). Mirror/cache
  adds no trust: content-addressed SHA-256, wrong bytes discarded (12 Verified).
- Release-carrying roots refuse remote *system groups* (`sources.rs release_refusal`);
  fresh-install default set comes from signed parts, not the catalog — bounds CHAIN-2
  for the shipped server groups on 1.2 roots (not user packages).
- A/B clean-path trial/held-back/rollback logic is sound and gate-proven
  (`ab-held-back`, `other-root-guard`, `machine-state*` pass); findings above are
  crash/interruption windows, not happy-path failures (02 Verified).
- Firewall default on fresh installs does close 9090 (`test-installed-boot.sh:91-97`
  asserts public zone lacks 9090, socket enabled, service idle; passes in gate) —
  CHAIN-4 is about updates, firewall death, and docs, not the fresh default.
- Recipe host confinement is real for non-Ginux runs (seccomp `execve/fork`, `openat2
  RESOLVE_BENEATH`, drop-to-run-uid, effects recipe root-owned/dev+ino gated, 12 Verified);
  Ginux exfil is port-only, not arbitrary host-file read.
- No private key material in published assets: only `2026-11.pub` ships; kernel
  module-signing key is not in base/boot/initramfs/ISO listings (18-2, 05-7 pattern scans).
  Restic pins are hash-pinned end-to-end, repo dir created 0700 (13 Verified).
- Audit baseline *is* generated and loaded on fresh installs (`887-byte audit.rules`
  matches augenrules simulation; watches all exist in artifact, 09 Verified) — CHAIN-8
  is about rotation/suspend/blind-spots, not absence.

## Bottom line
No single finding needs a novel zero-day: the dangerous paths are *compositions* —
plain-key/no-root-key signing (1) × unsigned Recipe index and Ginux port-network (2) ×
per-UID agent root grant with a forgeable question (3) × wildcard recweb + faillock (4) ×
unsigned ESP defeating LUKS (5) — each step individually disclosed or "by design", together
giving network/local/agent attackers paths to persistent root that A/B rollback, audit, and
backup as shipped do not undo. Operationally, mutable updates (no trial, no space preflight,
no power-cut tests) plus encrypted-headless recovery gaps (no TPM unlock, header backup,
watchdog/BMC) mean the likeliest production incident is self-inflicted bricking or lockout
with no remote recovery. 1.2-serial-3 is not production-ready until chains 1–6 and 10 have
the listed mitigations (or explicit, prominent limits naming the composed consequence).
