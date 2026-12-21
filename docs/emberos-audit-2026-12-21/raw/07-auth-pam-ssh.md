# EmberOS 1.2 serial 3 — adversarial audit 07: authentication, PAM, SSH, accounts, sudo

- Scope: `system-auth`/`password-auth`/`postlogin` generation, `pam_faillock`/`pam_pwquality`,
  `pam_deny` fallback, sudo-rs/sudoers, login/sshd/recweb PAM, root and system accounts,
  user creation, password policy, SSH drop-in precedence (10-hardening vs 50-redhat) and
  effective `sshd -T`, host keys, `authorized_keys`, root/password login, session limits,
  lockout DoS, empty passwords, NSS, machine accounts (builder sysusers and Recipe accounts).
- Date: 2026-12-21. Target: checkout `4daac15f` (release built from `c0f734b9`), published
  `emberos-3` artifact under `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/rootfs-source/`.
- Method: read-only source + artifact inspection (RPM payloads in `.artifacts/rpm-cache/rocky-10.3/`
  unpacked read-only to compare shipped files). No builds, gates, or VM runs.

## Findings

### EMBER-AUTH-1 — Root passwords have no quality or length enforcement anywhere

- Severity: Medium
- Confidence: confirmed-by-code (and by passing gate installs, below)
- Evidence:
  - `distro/builder/os-recipes/rpm-effects.rhai:149` writes the only pwquality line as
    `password requisite pam_pwquality.so try_first_pass local_users_only retry=3 authtok_type=`
    — no `enforce_for_root`. Shipped `/etc/security/pwquality.conf` (artifact) is the pam
    package's all-commented file (`# enforce_for_root`, `# minlen = 8`, …); the builder pins
    no values in `pwquality.conf` or `pwquality.conf.d/` (artifact dir is empty).
  - No other layer checks: `tools/recstrap/src/bin/recsetup/apply.rs:209-210` rejects only an
    *empty* password; the installer TUI accepts any non-empty twice-typed string
    (`tools/tui/apps/install/system-setup/src/presentation/use-setup.ts:381-400`) and its
    strength meter is cosmetic (`StrengthLine`, `cards.tsx:437`, colour by length/13 only).
  - Proof it is exercised: the test harness sets root's password to the variant id —
    `testing/install-tests/src/expect.rs:176-178` (`root_password` returns `&variant.id`,
    i.e. the 5-character `"ember"`) — fed to recsetup at
    `testing/install-tests/src/scenarios/install.rs:117,160`. The release gate
    (`20261221T092554Z-c0f734b9508b`) passes install/test-installed-boot for ember in ab,
    mutable and desktop flavours, so a 5-char root password is accepted in practice.
  - Non-root passwords only get quality via chpasswd's default PAM path (shadow-utils
    `chpasswd` uses PAM; service `passwd` → system-auth → pwquality with commented-default
    settings minlen 8/dictcheck), which is neither pinned by the builder nor checked in
    recsetup before applying — a weak user password fails late, in the passwords step, after
    the user-creation step has already run (`plan.rs:557-575`).
- Impact / attack path: the most privileged account's password (console recovery, `su` target)
  can be `"a"` or a dictionary word, set at install or later by `passwd` as root, despite the
  release notes claiming "password quality checks (pam_pwquality)"
  (`docs/website/src/releases/emberos-1.2.json:13`). Mitigations exist (root password is
  refused over SSH, root is faillock-exempt), hence Medium, not High.
- Recommended fix: add `enforce_for_root` to the pwquality line in `pam_stack`, write an
  explicit `/etc/security/pwquality.conf` (minlen, classes, dictcheck) from the builder,
  validate length/quality in recsetup `read_passwords` and the TUI before apply (fail in
  `plan`, not mid-apply), and change the harness root password to a compliant value so the
  gate actually proves enforcement.

### EMBER-AUTH-2 — pam_faillock thresholds disagree with each other and with the docs

- Severity: Medium
- Confidence: confirmed-by-code / confirmed-by-artifact (exact lock point needs-runtime)
- Evidence:
  - Auth-phase lines set `deny=5 unlock_time=900` (`rpm-effects.rhai:137,141-142`), but the
    account-phase line that enforces lockout for services that only run the account stack is
    bare: `account required pam_faillock.so` (`rpm-effects.rhai:145`), and
    `/etc/security/faillock.conf` ships all-commented, so it reads the defaults printed in
    that file: `deny = 3`, `unlock_time = 600`, `fail_interval = 900`.
  - `pam_faillock(8)` (host man page) also says command-line options are not recommended and
    `/etc/security/faillock.conf` should be used instead — Ember does the opposite (options
    on two of three lines, config file untouched).
  - Public claim: "pam_faillock, five tries and fifteen minutes"
    (`emberos-1.2.json:13`); manual checklist item repeats it and is unchecked
    (`testing/hardware/checklist.md:74`).
- Impact: effective lockout is phase-dependent — a password login that reaches the account
  phase can be locked at the conf default (3) while the auth lines say 5, and pubkey/account-
  only paths see unlock_time 600 while password paths see 900. The documented behaviour is
  not the shipped behaviour in at least one phase.
- Recommended fix: write `deny=5`, `unlock_time=900`, `fail_interval=900` into
  `/etc/security/faillock.conf` in `pam_stack` (builder-owned, like system-auth), drop the
  per-line duplicates, and assert the three values agree in a test.

### EMBER-AUTH-3 — Network-reachable lockout DoS on the admin account, including pubkey SSH

- Severity: Medium
- Confidence: confirmed-by-code (pubkey/account interaction needs-runtime)
- Evidence:
  - One shared tally: login, sshd (via password-auth), sudo, su (recweb sign-in uses `su`,
    `tools/recweb/src/server/signin.rs:158-172`) and recweb admin elevation (`sudo -k -S`,
    `tools/recweb/src/admin.rs:60-78`) all include system-auth with faillock.
  - Default network reachability once sshd is enabled: `PasswordAuthentication yes`
    (`rpm-effects.rhai:166`, deliberate) and the firewall public zone allows ssh
    (asserted at `testing/install-tests/test-scripts/test-installed-boot.sh:94`).
    `MaxAuthTries 4`/`LoginGraceTime 30` (`rpm-effects.rhai:170-171`) limit one connection,
    not reconnections.
  - The account-phase faillock check runs for pubkey logins too (OpenSSH `UsePAM yes` calls
    the PAM account stack even when the auth stack did not run; sshd refuses locked accounts
    regardless of auth type), so 3–5 bad *password* attempts deny the victim's *key* login.
  - recweb's own limiter was designed against exactly this — "Another address does not count
    there: otherwise whoever keeps guessing a name keeps its owner out"
    (`signin.rs:24-26`) — but the shared PAM tally reintroduces it for every service.
  - Root is exempt (no `even_deny_root` anywhere; correct per pam_faillock man page), but
    root's password is optional in the installer and the image ships root locked (`!`,
    `installed-system.rhai:405-408`), so an operator who skipped it has no guaranteed
    recovery during a lockout except waiting out unlock_time.
- Impact: any unauthenticated network peer who can reach port 22 (default-open in the public
  zone) — or port 9090 if the operator opens recweb, mitigated by default-closed
  (`test-installed-boot.sh:95`) — can repeatedly lock the wheel admin out of SSH, console,
  sudo and recweb for 10–15 minutes at a time.
- Recommended fix: document the tradeoff and the recovery path (set a root password or root
  key at install); consider excluding sshd password auth from faillock lockout of the account
  stack (auth-phase-only faillock, as in pam_faillock's first man-page example), raise deny
  for network services, or add sshd-level rate limiting (`MaxStartups`/fail2ban-style) —
  and test the chosen behaviour.

### EMBER-AUTH-4 — Builder sysusers can hand out a duplicate UID; diverges from Recipe's fixed copy

- Severity: Medium (latent: current artifact's UIDs are unique, verified)
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - Builder: `rpm-effects.rhai:495` allocates a `-` uid with `free.call(users + groups)`.
    Rhai map `+` overwrites same-name keys, so a group's gid hides the same-named user's uid
    from the used-set. The precondition exists in the shipped artifact today:
    `systemd-oom:x:996:999:` in `etc/passwd` vs `systemd-oom:x:999:` in `etc/group`
    (rootfs-source) — uid 996 is invisible to that merged map, so the *next* dynamic user
    allocated after systemd-oom would be offered 996 again.
  - Recipe's runtime copy already fixed and documented exactly this bug:
    `tools/recipe/src/accounts.rs:249-257` ("The builder's `users + groups` lets a group's id
    hide a same-named user's, which can hand out a user id twice"). The builder was not fixed.
  - Same divergence: builder processes only `g`/`u` lines (`rpm-effects.rhai:473,476`), so
    `u!` (fully locked) and `m` (membership) lines in a future locked package are silently
    skipped at build time; Recipe handles both (`accounts.rs:74-76,160-189`). Builder also
    never checks an explicit uid against already-used uids (`rpm-effects.rhai:490-499`).
  - Current artifact check: `awk` over rootfs-source `etc/passwd` shows no duplicate UIDs —
    the bug is latent, triggered by the next relock that adds a dynamic account.
- Impact: two passwd entries sharing a UID (auth/ownership ambiguity) or a missing
  `u!` service account, introduced silently by an otherwise routine Rocky relock.
- Recommended fix: port Recipe's prefixed-key `free()` and `u!`/`m` handling into
  `rpm-effects.rhai` sysusers (or generate the builder's accounts with the same code path),
  and add a builder assertion that passwd/group UIDs/GIDs are unique after sysusers.

### EMBER-AUTH-5 — Test coverage asserts auth by grep, not by behaviour

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `test-installed-boot.sh:60-63` only greps for `pam_faillock.so`/`pam_pwquality.so`/
    `PermitRootLogin prohibit-password`; `:64-79` does check nine `sshd -T` values (good),
    but nothing logs into the *installed release* sshd (no non-root password login, no
    refused root-password login, no key login), nothing exercises lockout, weak-password
    rejection, or sudo requiring a password (`runtime.sh:13` is `visudo -c` only).
  - `:149` checks only `^root::` — no audit that no account has an empty password field or
    that system accounts are locked.
  - `testing/gate.toml:35-38` admits the gap: "Wanted, not yet a scenario: EmberOS server
    checks (sshd enabled via the boot step, … wired-only NetworkManager, default server set
    installs)"; the matching manual items (log in over SSH, faillock locks after five,
    root password refused/key works) are all unchecked boxes at
    `testing/hardware/checklist.md:67,74,75`.
  - Release notes nonetheless claim a "tested security baseline" (`emberos-1.2.json:13`).
    The gate reports (release `20261221T092554Z`, published `20261221T123018Z`) pass
    test-installed-boot/runtime/install — proving boot and config *presence*, not auth
    *behaviour*.
- Impact: regressions in faillock thresholds (AUTH-2), pwquality (AUTH-1), sshd precedence
  beyond the nine checked keys, or sudo-rs policy semantics ship undetected.
- Recommended fix: add the missing Ember server scenario (enable sshd via recsetup service
  step; assert root-password refused, root-key and user password/key accepted, five-failure
  lockout and unlock, weak root/user passwords rejected, `sudo -n true` refused for wheel)
  and an all-accounts locked/empty-field audit in test-installed-boot.

### EMBER-AUTH-6 — SSH hardening leaves password auth permanently on and several defaults unexamined

- Severity: Low
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - `sshd_hardening` (`rpm-effects.rhai:156-174`) sets 9 keys. Everything else is inherited:
    `AllowTcpForwarding yes`, `AllowAgentForwarding yes`, `AuthenticationMethods` unset,
    `MaxStartups` default `10:30:100`, `MaxSessions` default 10 — all from Rocky
    `openssh-server` payload defaults (main `sshd_config` + `50-redhat.conf`, verified in
    the locked Rocky RPM). `GSSAPIAuthentication yes` from `50-redhat.conf` is not
    overridden by 10-hardening (no KDC/keytab exists, so it fails safe, but it is not
    "hardened off").
  - `PasswordAuthentication yes` is deliberate and disclosed ("a fresh server may have no
    authorised key yet", `rpm-effects.rhai:153-155`; release notes), but no tooling or doc
    turns it off afterwards: recsetup has no SSH key enrolment or password-auth choice
    (`plan.rs` users/passwords/services only), and no doc found instructs disabling it
    after adding a key (searched `docs/` for PasswordAuthentication guidance: none).
  - Session limits: `pam_limits` is in the stack (`rpm-effects.rhai:127`) but shipped
    `/etc/security/limits.conf` is all comments and `limits.d/` is empty (artifact), so no
    maxlogins/nproc/nofile policy exists. The `sshd -T` test (AUTH-5) checks none of the
    inherited keys above.
- Impact: a server administered by keys still accepts password guessing forever (throttled
  only by AUTH-3's lockout), and any authenticated account can forward ports/sockets.
- Recommended fix: in 10-hardening also set `AllowTcpForwarding`/`AllowAgentForwarding`/
  `GSSAPIAuthentication` to the intended values, cap `MaxStartups`, and give recsetup/TUI a
  "key-only SSH" outcome (enrol key → `PasswordAuthentication no`) or document the manual
  step in the install guide; extend the `sshd -T` assertions to the full intended set.

### EMBER-AUTH-7 — Password hashing pinned to sha512crypt; no reuse history; nothing pinned

- Severity: Low
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: the builder inherits systemd factory's `password sufficient pam_unix.so sha512
  shadow try_first_pass` verbatim and *throws if upstream changes it*
  (`rpm-effects.rhai:146-149`), so PAM-set passwords (passwd/chpasswd) are `$6$` sha512crypt
  (5000 rounds). Shipped `/etc/login.defs` declares `ENCRYPT_METHOD YESCRYPT`, which PAM
  never uses here — the distro config and the actual hashing disagree. There is no
  `pam_pwhistory` in the stack and `/etc/security/opasswd` is empty (artifact), so password
  reuse is unlimited; shadow aging is `99999` days (`system-files.rhai:24`, login.defs
  `PASS_MAX_DAYS 99999`) — passwords never expire.
- Impact: stolen-shadow cracking resistance is weaker than the shipped login.defs promises;
  reuse and non-expiry are undocumented choices, not configured policy.
- Recommended fix: drop the `sha512` argument (let libxcrypt/login.defs choose yescrypt) or
  set `yescrypt` explicitly, add `pam_pwhistory` if reuse matters, and pin the intended
  values in builder-written config instead of commented package defaults.

### EMBER-AUTH-8 — NSS references modules the Ember base does not ship

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence: builder writes `hosts: files myhostname mdns4_minimal [NOTFOUND=return] resolve
  [!UNAVAIL=return] dns` (`rpm-effects.rhai:192`) claiming the mdns module "comes with the
  desktop groups" (`:179-184`). Ember is headless and no recipe in its default server set
  installs `nss-mdns` (grep: only Fedora desktop-libs pins it); artifact has no
  `libnss_mdns*.so.2`. Likewise `libnss_resolve.so.2` ships (systemd-libs) but the
  `systemd-resolved` package is not in the Rocky lock (`ember-rpm-lock.rhai` has no resolved
  package; no `systemd-resolved.service` in artifact), so name resolution always falls
  through resolve→dns. The firewall recipe still opens the mdns service
  (`recipes/firewall.rhai:65`).
- Impact: `.local` names never resolve via mDNS on Ember and are queried to the upstream
  DNS server instead (internal hostname leakage, slow failures); the firewall opens 5353
  for a service that does not exist. Auth databases themselves (`passwd/shadow/group/gshadow:
  files systemd`) are correct — see Verified.
- Recommended fix: either add `nss-mdns` (+avahi or at least the module) to the Ember base
  or drop `mdns4_minimal` from the Ember nsswitch and the mdns firewall service; align the
  builder comment with reality.

### EMBER-AUTH-9 — sudo-rs runs Rocky's C-sudo sudoers with untested semantic drift, and a duplicate wheel rule

- Severity: Low
- Confidence: needs-runtime (syntax confirmed-by-artifact/gate)
- Evidence:
  - Artifact `/etc/sudoers` is Rocky's, mode 0640, including active `%wheel ALL=(ALL) ALL`
    and Defaults `!visiblepw`, `always_set_home`, `match_group_by_gid`,
    `always_query_group_plugin`. sudo-rs 0.2.16 (`sudo-rs/metadata.rhai`) must honour or
    ignore each; `visudo -c` passing (gate `runtime` scenario, `runtime.sh:13`) proves
    parseability, not identical semantics (e.g. HOME handling, group-plugin querying).
  - The wheel grant is duplicated: Rocky's sudoers already has the active %wheel line, and
    the builder writes the same grant again to `/etc/sudoers.d/10-wheel`
    (`distro/profile/src/lib.rs:161-166`, `installed-system.rhai:354-365`). Harmless today
    (both require a password; no NOPASSWD wheel rule — verified in artifact sizes/modes and
    by the scenario oracle at `testing/install-tests/src/scenarios/mod.rs:2178`), but two
    owners for one policy invites drift, e.g. an editor removing the "duplicate" in the
    wrong file.
  - The one NOPASSWD rule, `/etc/sudoers.d/recipe-ginux` (`%wheel … NOPASSWD: …guard *`,
    `tools/recipe/data/sudoers-recipe-ginux:24`, staged by `install-tools.rhai:193`), is
    correctly command-scoped; its own header notes image unpack as root follows symlinks
    and nothing caps a member's use — accepted exposure for wheel (already password-sudo to
    ALL), noted here only as sudoers scope.
- Recommended fix: ship a builder-owned `/etc/sudoers` (or strip Rocky's active %wheel line)
  so sudoers.d/10-wheel is the single wheel grant; add a runtime assertion of sudo-rs
  behaviour for the Defaults Rocky sets and for `sudo -l` output of a wheel user.

### EMBER-AUTH-10 — Locked root (`!`) silently defeats key-based root SSH that prohibit-password implies

- Severity: Low
- Confidence: needs-runtime (documented OpenSSH semantics)
- Evidence: image root shadow is `!` (`installed-system.rhai:406`); `PermitRootLogin
  prohibit-password` (`rpm-effects.rhai:165`) suggests key login should work, but OpenSSH
  refuses *locked* accounts for every auth type regardless of PermitRootLogin (sshd(8):
  "the account is checked… not accessible if it is locked", Linux locked = leading `!`).
  The TUI tells users "Left empty: Root cannot log in" (`cards.tsx:362`) — consistent for
  console — but nothing tells an operator who adds `/root/.ssh/authorized_keys` later that
  they must first set/unlock a root password; the hardware checklist expects "key-based
  root login works" (`checklist.md:75`) with no such caveat, and no test covers the
  locked-root case (gate installs always set a root password, AUTH-1).
- Impact: confusing silent denial of the documented recovery path; operators may weaken
  other settings chasing it.
- Recommended fix: document the interaction (install guide + checklist), or ship root's
  shadow as `*NP*`-style (no password possible, not "locked") per sshd(8) guidance when no
  root password is chosen.

## Verified correct

- PAM stack shape (artifact `etc/pam.d/system-auth`) matches the intended authselect-style
  stack: `pam_env` → faillock preauth → `pam_unix` sufficient → faillock authfail
  `[default=die]` → authsucc → `pam_deny required`; account: faillock → `pam_nologin` →
  `pam_unix` → `pam_permit`; `password-auth` is a pure include of system-auth, `postlogin`
  is keyinit-only, `other` denies everything, fingerprint/smartcard-auth fail closed with
  `pam_debug auth=authinfo_unavail` (`rpm-effects.rhai:38-50`). Builder throws if the
  upstream factory file stops matching its anchors (`:132-149`) — good relock hygiene for
  the file it generates.
- No `nullok` anywhere in the shipped stack; `PermitEmptyPasswords no`
  (`rpm-effects.rhai:168`) plus pam_unix without nullok means empty-password accounts
  cannot authenticate on console or SSH. System accounts are created locked (`!*`,
  `rpm-effects.rhai:509`; Recipe `accounts.rs:296`), have nologin shells
  (`sync`/`shutdown`/`halt` keep their non-shell programs and are not in `/etc/shells`),
  and group passwords are locked (`gshadow` `name:!::`).
- SSH precedence is correct: main config includes `sshd_config.d/*.conf` first, files sort
  lexically, so `10-hardening.conf` (0600 root) wins over `40-redhat-crypto-policies.conf`
  (crypto algorithms only) and `50-redhat.conf` — `X11Forwarding no` beats Rocky's `yes`,
  and the gate's `sshd -T` test asserts the effective values
  (`test-installed-boot.sh:64-79`, passing in both gate reports). `PermitRootLogin
  prohibit-password` + `KbdInteractiveAuthentication no` correctly closes the PAM
  keyboard-interactive bypass of prohibit-password. sshd is installed but **not enabled**
  (no wants-link in artifact; `test-installed-boot.sh:52`).
- Host keys: none shipped — no `ssh_host_*` in rootfs-source, and `tar --zstd -tf` over
  `base.tar.zst`/`parts-server.tar.zst`/`boot.tar.zst` shows no `ssh_host*` or
  `authorized_keys` entries. Keys are generated per-machine at enable time
  (`system-setup.sh:181-195` `ssh-keygen -A` before enabling; plus Rocky
  `sshd-keygen@.service` per-type units). No `authorized_keys` shipped; `AuthorizedKeysFile
  .ssh/authorized_keys` (Rocky main config), StrictModes default yes, homes forced 0700
  (`system-setup.sh:153-156`, login.defs `HOME_MODE 0700`).
- Live medium empty-root is mitigated as designed: root autologin on consoles and empty
  shadow password (`live-overlay.rhai:29,37`) but sshd off by default, and starting it
  still requires an operator-added key because `PermitEmptyPasswords no` +
  `prohibit-password` block password root login; release-media scenario proves injected
  keys/boot-injection are ignored and the live-help key path works (gate pass).
- sudo/sudoers basics: `/usr/bin/sudo` is sudo-rs root-owned 4111 with no second setuid sudo
  (`sudo.rhai:72`; C sudo binaries/plugins/`sudo.conf` removed, `:63-70`), `sudoedit` is a
  link, visudo is sudo-rs at the distro path, `/etc/sudoers` 0640 / `sudoers.d` files 0640
  (0440 in Recipe target metadata), no general NOPASSWD for wheel, recsetup refuses admin
  users when the target lacks its admin rule (`plan.rs:505-514`), user creation is
  locked-until-chpasswd (useradd default `!`, safe if apply is interrupted between steps),
  and passwords travel only via stdin, never argv (`apply.rs:195-225`, `plan.rs:564-574`).
- recweb auth plumbing: runs as its own locked `recweb` account (nologin, `!*`),
  sign-in goes through `su` as that unprivileged user so `pam_rootok` in pam.d/su cannot
  bypass (root sign-in refused in code, `signin.rs:134-143`; unknown/wrong passwords are
  indistinguishable with a 4s floor, `:19-22,261-266`), admin elevation through
  `sudo -k -S` with the password sent only after the prompt (`admin.rs:60-78`), and
  expired-password accounts are refused with a change-it-over-SSH message rather than
  locked in a loop. Port 9090 is closed by default in the public firewall zone.
- NSS auth databases: `passwd/shadow/group/gshadow: files systemd` — no remote NSS
  (no sssd/ldap), and the hosts line's `[!UNAVAIL=return]` correctly falls through to
  `dns` when resolved is unavailable (only the mdns module is missing, AUTH-8).
- Audit coverage of identity files: builder baseline watches passwd/group/shadow/gshadow,
  sudoers(+d), pam.d, security/, sshd_config(+d) (`audit-rules.rhai:18-27`).

## Hypotheses checked and rejected

- "chpasswd bypasses PAM/pwquality entirely": rejected for non-root users — shadow-utils
  chpasswd uses PAM by default (chpasswd(8)), service `passwd` includes system-auth; the
  real gap is root-only exemption plus unpinned defaults (AUTH-1). The 5-char gate root
  password proves the root exemption path is live.
- "10-hardening loses to 50-redhat": rejected — sshd first-value + lexical include order
  make 10 win; confirmed by the passing `sshd -T` gate test and the artifact file set.
- "resolve-before-dns breaks DNS": rejected — `[!UNAVAIL=return]` falls through to `dns`
  exactly when resolved is unavailable; the defect is only the absent mdns module (AUTH-8).
- "pam_sepermit in pam.d/sshd denies logins without SELinux": rejected in practice —
  gate SSH logins to installed systems (test hooks) pass with the shipped pam.d/sshd and
  empty sepermit.conf; consistent with no-mac disclosure.
- "duplicate UID already shipped": rejected for serial 3 (verified unique), retained as
  latent relock risk (AUTH-4).
