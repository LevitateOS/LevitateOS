# EmberOS 1.2 serial 3 — adversarial audit 08: MAC, sandboxing, privilege boundaries

- Scope: mandatory access control, systemd service sandboxing, Recipe/Ginux
  isolation, root privileges, recweb/recmcp isolation, sudo/sudo-rs, file
  permissions/setuid/capabilities, agent-with-root model. Inspected
  `tools/recipe`, `tools/recmcp`, `tools/recweb`, `distro/builder`,
  `distro/variants/{ember,_shared}`, `recipes/` (Ember groups), relevant docs
  and tests, plus the published artifact
  `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/base.tar.zst`
  (21,698 entries listed read-only) and gate reports
  `20261221T123018Z-6a57d389524d` (published, pass) and
  `20261221T092554Z-c0f734b9508b` (source c0f734b9, pass).
  `tools/ginux` worktrees/forks were not touched; Ginux behaviour is assessed
  from Recipe's own guard/docs, which pin its backend and limits.
- Date: 2026-12-21. Repo checkout 4daac15f; release source c0f734b9.
- Known-disclosed `no-mac` is not re-reported as new where accurate; findings
  below are where the disclosure is wrong, understated, or a mitigation is
  missing.

## Findings

### EMBER-MAC-1 — No MAC policy, and most own/upstream services have little or no systemd sandboxing either
- Severity: High
- Confidence: confirmed-by-artifact / confirmed-by-code
- Evidence:
  - Disclosure: `docs/website/src/releases/limits.json:493-506` (`no-mac`):
    "services run with systemd limits rather than a mandatory access control
    policy".
  - Artifact `base.tar.zst`: `etc/selinux/` holds only `semanage.conf` (no
    `config`, no policy store); `var/lib/selinux/` contains only an empty
    `tmp/` dir. No `selinux-policy*`/`policycoreutils` in artifact listing.
    Builder adds zero sandbox drop-ins: `rg "ProtectSystem|NoNewPrivileges|
    PrivateTmp|DynamicUser|SystemCallFilter" distro/builder recipes/*.rhai`
    hits only the recweb comment below and recmcp-connect.
  - `sshd.service`/`sshd@.service` extracted from artifact: no `User=`,
    `Protect*`, `NoNewPrivileges=`, `CapabilityBoundingSet=`,
    `SystemCallFilter=` at all — runs as root with full capabilities.
  - `auditd.service` extracted: only `MemoryDenyWriteExecute`,
    `LockPersonality`, `RestrictRealtime`; `#ProtectKernelModules=true` is
    commented out in the shipped unit.
  - Own root units extracted from artifact have no sandboxing and no `User=`:
    `recguest.service` (QEMU guest agent, `ExecStart=/usr/bin/recguest`),
    `recupdate-notice.service`, `recupdate-after-update.service`,
    `recboot-refresh.service` (writes the ESP/firmware entries).
  - Counter-example showing the variance is upstream luck, not policy:
    `chronyd.service` extracted has a full sandbox (ProtectSystem=strict,
    CapabilityBoundingSet denials, SystemCallFilter, RestrictNamespaces).
- Impact: The `no-mac` text implies a systemd-limits floor that does not
  exist for sshd, auditd, recguest, recupdate and recboot. Any RCE in those
  (sshd is network-facing root by design) or in a future default-set service
  is unconfined: read `/etc/shadow`, TLS/SSH host keys, write the shared
  `/etc` overlay and `/var`, tamper with audit logs. With Secure Boot off
  (disclosed) there is no second kernel boundary either.
- Recommended fix: Ship builder-generated drop-ins for every enabled unit
  (`ProtectSystem=strict`, `ProtectHome=`, `PrivateTmp=`, `NoNewPrivileges=`,
  `CapabilityBoundingSet=` minimal, `SystemCallFilter=`, `RestrictAddressFamilies=`,
  `ProtectKernelModules/Tunables/ControlGroups=`), tested per service;
  correct `limits.json` to state which services are actually sandboxed.
  Longer term implement the SELinux design already written
  (`docs/production-readiness-designs/19-kernel-and-mac-hardening.md` §C) or
  state plainly that no server daemon is confined.

### EMBER-MAC-2 — recweb: network admin console deliberately runs with no sandbox, and brokers user passwords
- Severity: High
- Confidence: confirmed-by-code (exploit chain needs-runtime)
- Evidence:
  - `tools/recweb/data/recweb.service:9-14,18-26`: runs as `User=recweb`,
    `StateDirectoryMode=0700`, but comment explicitly forbids
    `DynamicUser=`, `NoNewPrivileges=true`, `SystemCallFilter=`,
    `ProtectSystem=`, `ProtectHome=`, `PrivateTmp=`, `PrivateDevices=` and
    "every Restrict* setting", KillMode=process. Shipped verbatim via
    `recipes/web-console.rhai:80-83,105` (socket linked into
    `etc/systemd/system/sockets.target.wants/` at boot).
  - `tools/recweb/data/recweb.socket:6`: `ListenStream=9090` (all
    interfaces), socket-activated. Firewall default-closed is the only
    network mitigation (`recipes/firewall.rhai:63-73`); the firewall is a
    removable Recipe group, zones are admin-changeable, and recweb itself
    does not depend on it (`recipes/web-console.rhai:53-55`).
  - TLS is self-signed per host (`tools/recweb/src/server/tls.rs:1-3,81`
    `with_no_client_auth()`, key written `0o600` at `tls.rs:103`, cert 2
    years) — users cannot authenticate the console, so a network attacker
    who gets 9090 opened can phish the sign-in password the console exists
    to collect.
  - Password brokering: sign-in runs `su` as the named person
    (`tools/recweb/src/server/signin.rs:133-170`), admin elevation runs
    `sudo -k -S` with the same password typed after the prompt
    (`tools/recweb/src/admin.rs:34-75`). A compromised recweb process is
    therefore positioned to harvest wheel users' passwords as they sign in
    and elevate; with no `ProtectSystem=`/`PrivateTmp=`/seccomp it can also
    write anywhere the `recweb` user or its per-user helpers can, read
    `/var/lib/recweb/server.key`, and persist in `/var`.
- Impact: The one network-facing admin surface with a terminal
  (`tools/recweb/README.md:16,148`) is the least confined daemon in the
  base/default set. Pre-auth memory bug → code exec as `recweb` at minimum;
  steady-state compromise → credential harvesting → root via wheel sudo.
- Recommended fix: Split the broker from the web front-end: keep the
  network process sandboxed (`ProtectSystem=strict`, `PrivateTmp=yes`,
  `NoNewPrivileges=yes`, `SystemCallFilter=@system-service`,
  `CapabilityBoundingSet=`) and move password/sudo actions to a narrow
  root helper reached over a peer-credential Unix socket (the recmcp
  helper pattern), accepting that `NoNewPrivileges` cannot be inherited by
  sudo children. Until then, document in release limits that 9090 must not
  be exposed, and add a gate scenario asserting the unit's sandbox posture.

### EMBER-MAC-3 — Recipe/Ginux guard: passwordless root helper for all of wheel, shared host uid, no per-user caps
- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recipe/data/sudoers-recipe-ginux` (shipped in artifact as
    `etc/sudoers.d/recipe-ginux`, mode 0440): `%wheel ALL=(root) NOPASSWD:
    /usr/libexec/recipe/recipe-ginux-guard --protocol 1 --state-root
    /var/lib/recipe/ginux --run-root /run/recipe/ginux *`, installed by
    `distro/builder/os-recipes/install-tools.rhai:71-72,193`
    (`--sudoers wheel`). The file's own header admits it is "a passwordless
    sandbox … not unconditionally harmless".
  - Admitted residual exposure, `tools/recipe/docs/runtime-limits.md:167-230`:
    every user's workload runs as host uid 65534 (R15, deferred, :186-191);
    no per-user instance/cache caps (:192-197); guard passes
    `--work-overcommit` through (`recipe-ginux-guard.rs:622,1332-1335`), so a
    member can fill the shared disk with many runs; storage cap falls back
    to uncapped on hosts without overlay (`runtime-limits.md:43-47`); image
    unpack-as-root symlink fixes R13/R14 are "fixed in the fork's working
    tree, not yet run" (:172-185).
  - Network grants are per-port on the shared host network — any address on
    a granted port, no connection/byte cap (`runtime-limits.md:58-71`).
  - Backend is ptrace mediation, not a VM: guard shape
    `BACKEND="ptrace-native"`, catalog 1002
    (`tools/recipe/src/bin/recipe-ginux-guard.rs:118-123`).
- Impact: On a multi-user/multi-agent Ember server, any wheel account (and
  any process running as one, e.g. a prompted agent) can launch
  root-mediated workloads with no password and no quota; a Ginux/helper
  mediation flaw or a malicious-but-trusted image puts all users' workloads
  (same host uid) and the host disk at risk. Mitigating fact, honestly
  noted in the same docs: wheel already has password sudo
  (`%wheel ALL=(ALL:ALL) ALL` in artifact `etc/sudoers.d/10-wheel`), so the
  incremental privilege is passwordlessness + shared-uid co-tenancy, not
  first-time root. This residual-risk list is in Recipe docs but not in the
  EmberOS release limits shown to server operators.
- Recommended fix: Surface the runtime-limits residuals in `limits.json`
  for EmberOS; drop `--work-overcommit` for non-root guard callers; add
  per-uid instance/disk caps; run the R13/R14 root symlink tests in the
  gate against the pinned fork (release.json pins ginux
  223de6632134e9c58174bed34ad3a462a0eb7351) and record the result.

### EMBER-MAC-4 — recmcp grant is per-UID, not per-agent: any process as that user bypasses the human ask
- Severity: High
- Confidence: confirmed-by-code
- Evidence:
  - Grant = root-owned JSON + sudo rule in `/etc/sudoers.d/recmcp-<uid>`:
    `<name> ALL=(root) NOPASSWD: NOSETENV: <recmcp> root-helper`
    (`tools/recmcp/src/grant.rs:640-669`), default 8h (`grant.rs:44,522`),
    but `--for` accepts up to 10 years (`grant.rs:46,472`) and
    `--until-removed` never expires (`grant.rs:433-435,522`).
  - Helper trusts only sudo's uid and its own op table; the human-ask
    fields are ignored: "Whoever sends the request may be anybody who runs
    as that account… `by` and `confirmed_by` … decide nothing"
    (`tools/recmcp/src/helper.rs:15-20`, enforced :492-503). Direct callers
    therefore skip `ask.rs` entirely.
  - Admitted in the grant's own explainer: "every program that runs as
    `NAME` can do all of this without a question, not only the agent"
    (`tools/recmcp/src/grant.rs:894-901`).
  - What the table allows at `change` level includes opening/closing
    firewall ports and services, restarting, installing system recipes and
    `recipes.put` (write a new system recipe that later runs as root):
    `tools/recmcp/src/helper.rs:67-91`. Helper-side limits do block kept
    services (systemd-*, audit*, polkit*, dbus*, getty, user*, …):
    `tools/recmcp/src/limits.rs:71-112,243-335` — verified good, but port
    opening and recipe installation remain.
- Impact: A prompt-injected or compromised agent — the stated product
  model (agent with root, mitigated by A/B rollback) — or any malware
  running as the granted user can, for the whole grant window and with no
  human in the loop, open firewall ports, install system software into the
  spare root, put a recipe into the system's own recipe folder, and
  stop/start non-kept services. The 2KB human question in `ask.rs` is
  advisory against the MCP server path only, not against the uid.
- Recommended fix: Bind the grant to the agent client's identity (peer
  credentials/pidfd/session of the process that received the human yes, or
  a short-lived HMAC token minted by `ask::need` and verified by the
  helper); cap `--for` to hours and require re-authorisation for
  `until-removed`; state the per-uid scope in EmberOS release limits
  (currently only "installs and removes software with Recipe" is claimed,
  `emberos-1.2.json:17`).

### EMBER-MAC-5 — A/B rollback does not undo shared-state damage: prepare-level installs write accounts into shared /etc and /var
- Severity: Medium
- Confidence: confirmed-by-code (admitted in code)
- Evidence: `tools/recmcp/src/grant.rs:11-13` (both roots share `/etc` and
  `/var`, and with them every grant); grant explainer
  `grant.rs:877-891`: "Software installed in the spare root can add
  accounts of its own to /etc and first files of its own to /var, and both
  roots share those… What that does not undo: software installed there can
  add accounts of its own to /etc and first files of its own to /var";
  same admission in `tools/recmcp/src/instructions.rs:37-41` ("Both roots
  share /etc and /home: going back to the other root undoes no setting").
  Recipe applies sysusers from a change's own `usr/lib/sysusers.d` into the
  target root (`tools/recipe/src/accounts.rs:3-11`,
  `system.rs:1657-1687`).
- Impact: The `prepare` level is presented as "fill the spare root; the
  running system stays as it is" (`grant.rs:881-891`), and A/B rollback is
  the safety story for agent mistakes. But a prepare-level install (no
  per-change ask) that carries sysusers/systemd units/home-state changes
  persists accounts, group memberships and first-run `/var` state across
  both roots immediately — rollback to the previous root does not remove
  them, and a wheel-group membership or new account in shared `/etc`
  survives. Severity is bounded because system recipes must come from
  root-owned sources (`helper.rs:744-845` only_roots_recipes) and `change`
 level ops are asked on the MCP path.
- Recommended fix: Either write spare-root sysusers/account changes only
  into the spare root's pre-overlay `/etc` layer so they activate on
  boot-other, or downgrade the claim everywhere (release notes, grant
  explainer is already honest; `emberos-1.2.json:17-18` is not) and add a
  gate scenario proving what does/does not survive `recab` rollback.

### EMBER-MAC-6 — Published claim "Landlock confines Recipe's sandboxed programs" is not true of the shipped code
- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `docs/website/src/releases/limits.json:497`: "Landlock confines
    Recipe's sandboxed programs."
  - `rg -i landlock tools/recipe/src` → no hits. Project boundary doc:
    "Landlock as a second wall is not added; that is the user's call"
    (`docs/recipe-ginux-boundary.md:400`).
  - Actual host-run confinement is in-process: path resolution with
    `openat2(RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS|RESOLVE_NO_MAGICLINKS)`
    (`tools/recipe/src/helpers/confine.rs:29-38,588-634`), a narrow seccomp
    filter refusing only `execve/execveat/fork/vfork/clone3` and non-thread
    `clone` (`tools/recipe/src/worker/run.rs:384-417`), dropped caps and
    per-run slot uids (`tools/recipe/src/host/identity.rs:5-20,481-603`).
    Ginux runs use the ptrace-native contract (guard.rs:118 above), whose
    filesystem denial for `/inputs` is explicitly "a check of the path
    strings … not a kernel barrier" (`runtime-limits.md:104`).
- Impact: Operators reading the production-readiness limits are told a
  kernel LSM confines recipe code; in fact confinement rests on Recipe's
  own helper checks inside the worker process plus ptrace mediation, with
  no Landlock second wall if a helper check is bypassed (socket() is not
  even filtered in host runs; only root-effects runs forbid sockets plus
  io_uring, `worker/run.rs:419-447`).
- Recommended fix: Correct `limits.json` to describe the real mechanisms
  and their limits (slot uid, no-new-privs, exec/fork seccomp, openat2
  path confinement, ptrace contract, shared host uid 65534); or add an
  actual Landlock ruleset for host workers as the kernel already enables
  it (`distro/variants/_shared/kconfig:609`).

### EMBER-MAC-7 — Kernel MAC posture is unpinned: SELinux/LSM selection comes only from x86_64_defconfig; unprivileged userns unrestricted
- Severity: Low
- Confidence: confirmed-by-code / needs-runtime
- Evidence:
  - Shared kconfig pins Landlock/lockdown but no SELinux:
    `distro/variants/_shared/kconfig:606-618`
    (`CONFIG_SECURITY_LANDLOCK=y` etc., no `CONFIG_SECURITY_SELINUX*`, no
    `CONFIG_LSM=`); `distro/variants/ember/kconfig:1-24` adds none.
  - Kernel configure starts from defconfig then appends kconfig
    (`distro/builder/os-recipes/linux-compile.rhai:44-61`);
    `kconfig_dropped` only fails when a *pinned* line disappears, so a
    defconfig change in a kernel bump silently alters the LSM list.
    Design doc records the built Levitate/Acorn kernels carry
    `SECURITY_SELINUX=y … DEFAULT_SECURITY_SELINUX=y` with develop mode
    (allow-all with no policy):
    `docs/production-readiness-designs/19-kernel-and-mac-hardening.md:13-16`
    (same pipeline builds Ember's 6.18.70; not re-verified in the shipped
    vmlinuz, which carries no IKCONFIG block).
  - `CONFIG_USER_NS=y` (`kconfig:81`), no
    `kernel.unprivileged_userns_clone`/AppArmor userns restriction in
    artifact sysctl files (`etc/sysctl.conf` is stock comments,
    `usr/lib/sysctl.d/` holds only upstream defaults), while the artifact
    ships file-capped `newuidmap`/`newgidmap` (see Verified correct).
    `runtime-limits.md:123-125` notes the old userns-restriction workaround
    is gone because Ginux now runs via the root helper.
- Impact: MAC-related kernel configuration can drift undetected between
  releases, and any local user can create user namespaces — the largest
  modern kernel attack-surface on a multi-user server — with no sysctl
  gate. Combined with EMBER-MAC-1 (empty policy), SELinux if compiled in
  is inert but also unasserted: no gate scenario checks `getenforce`,
  LSM list, or userns sysctl (searched `testing/install-tests`: no
  selinux/getenforce/systemd-analyze-security assertions; published gate
  report lists `host checks … not built yet` as skipped).
- Recommended fix: Pin `CONFIG_SECURITY_SELINUX{,_BOOTPARAM,_DEVELOP}` and
  `CONFIG_LSM=` explicitly (or set SELinux `=n` deliberately, as design 19
  proposes for AcornOS), and decide+enforce an unprivileged-userns sysctl
  for EmberOS servers; add a boot scenario asserting the intended values.

### EMBER-MAC-8 — Root-effects recipe runs target-root programs on the host; mount-namespace protection has a silent fallback
- Severity: Low
- Confidence: confirmed-by-code / needs-runtime
- Evidence: Effects recipe "runs on the host, and it is the one recipe that
  may start programs there" (`tools/recipe/README.md:229-232`); protection
  is a mount namespace made read-only/NOSUID/NODEV
  (`tools/recipe/src/host/root_view.rs:98-118`) **only if the kernel
  permits it** — otherwise "inputs/root is a link to the root and the
  unprivileged uid alone protects it: … a folder everyone may write (tmp)
  does not [stay protected]" (`root_view.rs:15-19`), with only a
  diagnostic line (`root_view.rs:57-66`). Workers/programs inherit the
  slot uid, seccomp forbids sockets/io_uring but allows exec/fork
  (`worker/run.rs:419-447`), and `confine::program` only checks the
  program path lies in the target root (`helpers/confine.rs:308-324`).
- Impact: On the normal EmberOS systemd+root path the namespace should
  succeed, so this is a defence-in-depth downgrade path, not a default
  hole: where it is refused (nested containers, odd kernels), cache-rebuild
  programs from a just-installed root execute with write access to any
  world-writable directory in that root. No gate evidence was found that
  asserts the namespace was actually entered on the release path.
- Recommended fix: Fail closed (refuse the effects run) when the namespace
  cannot be made for a root coordinator, or log at error level and surface
  `effects.status`; add a scenario asserting `RootView` was used.

### EMBER-MAC-9 — Live medium: passwordless root on every console (disclosed in /etc/issue, still an unattended-boot risk)
- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `distro/builder/src/install_ux.rs:23-27`
  (`LIVE_LOGIN_HINT = "root is logged in on every console (no password)"`),
  split pane left side is a root login shell (`install_ux.rs:85-95`);
  SSH on live is off unless manually started with a key
  (`install_ux.rs:29-42`), which is correct. Base image root account is
  locked (`etc/shadow` root `!` in artifact), so this is live-only.
- Impact: A server booted from this ISO with a BMC/virtual console attached
  hands a root shell to whoever can reach that console, and the live
  environment has network tools (`capabilities.txt:39-56`). Standard
  installer behaviour, but worth stating for a "production server" claim:
  treat the ISO as a root credential.
- Recommended fix: Keep SSH off (already), consider requiring Enter/EULA
  acknowledgement before the root shell on network-facing live boots, and
  keep the hint; no gate change needed.

## Verified correct

- Artifact file permissions (`base.tar.zst`, 21,698 entries scanned):
  **zero world-writable files/directories**. Setuid/setgid set is the
  standard Rocky set plus sudo-rs: `chage, chfn, chsh, gpasswd, mount,
  newgrp, passwd, su, umount, write (setgid tty), dbus-daemon-launch-helper,
  utempter, pam_timestamp_check, unix_chkpwd`, and `usr/bin/sudo`
  `---s--x--x` (0o4111, `distro/builder/os-recipes/sudo.rhai:72`), single
  setuid sudo after C sudo removal (`sudo.rhai:13-16,61-73`). No
  surprising setuid surprises from our own tools (`recipe`, `recmcp`,
  guard and Ginux helper are plain 0755 in artifact).
- Sensitive files: `etc/shadow`/`etc/gshadow` 0600, `etc/sudoers` and
  `etc/sudoers.d/*` 0440 with `etc/sudoers.d` 0750, `etc/ssh/sshd_config*`
  0600, audit rules 0640 (`distro/builder/os-recipes/audit-rules.rhai:14-37`
  baseline: identity/scope watches, module-load and `euid=0,auid>=1000`
  execve auditing, `--loginuid-immutable`). Root password locked (`!`) in
  base shadow.
- sudo-rs is pinned (0.2.16, `distro/builder/os-recipes/sudo-rs/metadata.rhai:11`;
  features `pam-login, apparmor` at `distro/builder/src/sudo_rs.rs:29` — note
  the apparmor feature has no shipped AppArmor profile/LSM on Ember, see
  EMBER-MAC-7). Wheel sudo is password-required (`%wheel ALL=(ALL:ALL) ALL`,
  artifact `etc/sudoers.d/10-wheel`); sshd hardening drop-in refuses
  password root login, empty passwords and X11 forwarding
  (`etc/ssh/sshd_config.d/10-hardening.conf` in artifact).
- Only 4 file-capability xattrs in base metadata
  (`.recipe-target-metadata.json`): `arping`/`clockdiff` (CAP_NET_RAW class)
  and `newuidmap`/`newgidmap` (CAP_SETUID/CAP_SETUID-class userns helpers) —
  upstream Rocky's expected set, preserved through Recipe's validated
  capability handling (`tools/recipe/src/target.rs:1147-1176`,
  `helpers/target.rs:522-547`). Recipe refuses setuid/setgid in user
  `package` outputs (`tools/recipe/src/packages.rs:909-911,944-947`); system
  outputs may carry them only via target metadata for RPM payloads
  (`docs/recipe-format.md:398-402`) — consistent with the artifact scan.
- Recipe host worker is genuinely hardened for what it is: slot uids
  0x70000000+ with capability bounding set emptied, securebits locked,
  `no_new_privs`, PDEATHSIG, core dumps off (`host/identity.rs:481-603`),
  worker re-checks non-root + clears caps + `PR_SET_DUMPABLE=0`
  (`worker/run.rs:316-352`), descriptor-based `openat2` confinement
  (`helpers/confine.rs:29-38`). Root-effects programs get NOSUID/NODEV
  read-only mounts when the namespace is available (EMBER-MAC-8 fallback
  aside).
- recmcp helper re-checks everything at root: op allowlist table
  (`helper.rs:67-91`), grant re-read before and after checks
  (`helper.rs:492-526`), `root_alone` path ownership checks
  (`grant.rs:260-324`), only-root-owned recipe sources/folders
  (`helper.rs:744-845,952-1012`), kept-service blocklist with transitive
  unit-graph analysis (`limits.rs:71-335`), runs detached in a systemd
  unit the caller cannot stop mid-change (`helper.rs:335-396`).
  Grant/sudoers files are written atomically, visudo-checked, 0440/0644
  (`grant.rs:643-717`), and revocation removes grant first (`grant.rs:726-754`).
  Dedicated gate scenarios exist (`testing/install-tests/src/scenarios/
  recmcp_limits.rs`, `recmcp_agent.rs`, `recmcp_one_root.rs`); published
  gate passed `recmcp MCP conformance tests` and `recipe e2e`.
- recweb authentication mechanics are careful even though the unit is
  unsandboxed (EMBER-MAC-2): root sign-in refused, passwords only sent
  after `su`/`sudo` prompts, equal-time refusals, per-address attempt
  limits (`tools/recweb/src/server/signin.rs:18-45,75-121`), same-origin
  checks and Strict/HttpOnly session cookie
  (`tools/recweb/src/server/api.rs:17-19,195-197,440-452`), TLS key 0600 in
  a 0700 state directory. Firewall group leaves 9090 closed in the public
  zone by default (`recipes/firewall.rhai:63-73`).
- Kernel baseline is real where pinned: Landlock, lockdown LSM, module
  signatures, audit, Yama, DMESG restrict, stack protector/FORTIFY,
  `CONFIG_LEGACY_TIOCSTI=n`, SysRq limited to sync
  (`distro/variants/_shared/kconfig:606-633,683-684,1032-1043`); installed
  init enforces module signatures and disables kexec unless
  `module.sig_enforce=0` (release notes `emberos-1.2.json:14`).

## Scope gaps

- `parts-server.tar.zst` payloads (firewalld/NetworkManager/recweb units
  as installed by Recipe groups) were assessed from their recipes
  (`recipes/firewall.rhai`, `recipes/network.rhai`, `recipes/web-console.rhai`)
  and the recweb unit source, not by unpacking every blob; per-package
  setuid/capability creep in groups was not exhaustively scanned.
- Whether the shipped 6.18.70 vmlinuz has SELinux compiled in (and with
  `DEVELOP=y`) could not be read from the artifact (no IKCONFIG block);
  EMBER-MAC-7 is therefore confirmed for the build pipeline + sibling
  kernels, needs-runtime for the exact Ember kernel.
- No runtime exploitation was attempted (read-only audit); recweb/recmcp
  attack chains are code-confirmed paths, marked needs-runtime where a
  further bug or misconfiguration is required.
