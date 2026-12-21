# EmberOS audit 10 — network services, firewall and remote attack surface

Scope: default/enabled services at boot, NetworkManager, firewalld public
zone, recweb socket/TCP 9090, sshd, mDNS/DHCPv6, listening sockets,
nftables/iptables, IP forwarding, IPv6, DNS/NTP, sysctl hardening, service
exposure at boot, docs vs config, default credentials/keys, banner, and the
9090 closure claim. Inspected `recipes/firewall.rhai`, `recipes/web-console.rhai`,
`recipes/network.rhai`, `distro/builder/os-recipes/installed-system.rhai` and
`rpm-effects.rhai`, `tools/recweb/` (source + data units), the shipped
release tree under
`.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/` (rootfs-source,
parts-server RPMs extracted to scratch), tests and docs.

Date: 2026-12-21. Target: EmberOS 1.2 serial 3 (`emberos-3`, built from
c0f734b9), checkout at 4daac15f. Read-only audit; no builds or boots run.

---

## EMBER-NET-1 — Official docs open recweb in the `trusted` zone, which either does nothing or opens everything

- Severity: **Medium**
- Confidence: **confirmed-by-code**
- Evidence:
  - `docs/content/src/content/01-getting-started/07-post-installation.ts:29`:
    `firewall-cmd --zone=trusted --add-port=9090/tcp --permanent && firewall-cmd --reload`
  - `docs/content/src/content/04-architecture/05-emberos.ts:51`:
    `firewall-cmd --zone=trusted --add-service=recweb --permanent && firewall-cmd --reload`
  - `testing/hardware/checklist.md:70`: "recweb starts on its socket when
    port 9090 is opened on a trusted zone"
  - The shipped `trusted.xml` (extracted from the pinned Rocky
    `firewalld-2.4.3-4.el10_2.noarch` RPM in parts-server) is
    `<zone target="ACCEPT">` — "All network connections are accepted."
  - The default zone is `public` (`DefaultZone=public` in the shipped
    `/etc/firewalld/firewalld.conf`; no NetworkManager connection ever sets
    a zone — `recipes/network.rhai:63-75` writes no zone). Adding a
    port/service to `trusted` therefore has **no effect** on the LAN
    interface, which stays in `public`.
- Impact / attack path: An administrator following the official pages either
  concludes recweb is broken, or completes the missing step themselves
  (`--zone=trusted --change-interface=<iface>` / add-source), at which point
  the zone's `target="ACCEPT"` admits **every** port — sshd, chronyd UDP 123,
  recweb 9090 and any future service — instead of just 9090. This is the
  opposite of the stated intent ("open it only on a trusted network",
  `docs/website/src/releases/emberos-1.2.json:16`). The correct command is
  `--zone=public --add-service=recweb --permanent` (or an `--add-source`
  restriction), which neither page gives.
- Recommended fix: Replace both documented commands with the public-zone
  form (optionally with `--add-source=<admin-subnet>`), fix the hardware
  checklist line, and add a VM check that the documented incantation makes
  9090 answer from the LAN while 123/22 policy is unchanged.

## EMBER-NET-2 — recweb's wildcard socket makes 9090's closure depend entirely on firewalld staying alive

- Severity: **Medium**
- Confidence: **confirmed-by-code** (stop/removal paths);
  **needs-runtime** (boot-window race)
- Evidence:
  - `tools/recweb/data/recweb.socket`: `ListenStream=9090` (no bind
    address ⇒ IPv4+IPv6 wildcard), `WantedBy=sockets.target`. The shipped
    prebuilt archive in parts-server is byte-identical to `tools/recweb/data/`.
  - `recipes/web-console.rhai:105` enables the socket at boot
    (`sockets.target.wants/recweb.socket`); `:98-105` only asserts
    `WantedBy=sockets.target`.
  - `recipes/web-console.rhai:53-55`: "It does not depend on the firewall
    group, so either can be removed alone." `deps = []`.
  - `recipes/firewall.rhai:68` is the only thing enabling `firewalld.service`;
    the shipped `firewalld.conf` has `CleanupOnExit=yes` (stopping firewalld
    flushes the ruleset).
  - `firewalld.service` (Rocky RPM) is `WantedBy=multi-user.target`,
    `Before=network-pre.target`; `recweb.socket` has no ordering against
    firewalld and binds during the sysinit/sockets phase.
- Impact / attack path: The "closed by default" posture
  (`docs/website/src/releases/emberos-1.2.json:16,23,37`) holds only while
  firewalld runs with the public zone bound. Concrete fail-open paths:
  (a) boot window — the socket listens before firewalld loads nft rules; a
  LAN peer racing boot can complete a handshake into the socket backlog
  (established flows are then accepted by zone chains), needs-runtime to
  confirm; (b) `systemctl stop firewalld` flushes all rules
  (`CleanupOnExit=yes`) and instantly exposes 9090, 22 (if sshd enabled) and
  123; (c) `recipe --system remove firewall` (a supported, receipted
  operation) leaves the enabled recweb socket with **no firewall at all** —
  no doc warns that removing `firewall` while keeping `web-console` exposes
  the admin console. Inverse corner: if an admin permanently added the
  `recweb` service to a zone and then removes `web-console`, the zone file
  references a service definition that no longer exists
  (`/usr/lib/firewalld/services/recweb.xml` is removed with the group) —
  firewalld's reaction to a missing service is untested.
  Defense in depth is absent by design: `recweb.service` explicitly forbids
  `ProtectSystem=`, `PrivateTmp=`, `NoNewPrivileges=` etc.
  (`tools/recweb/data/recweb.service` comment block) and the socket is not
  loopback-only, even though the docs' recommended access path (SSH tunnel)
  would work with a loopback bind.
- Recommended fix: Make `web-console` depend on (or at least warn/refuse
  removal alongside) `firewall`; order `recweb.socket` after
  `firewalld.service`; consider loopback bind with the tunnel as the
  documented path. Add tests: stop/disable firewalld ⇒ 9090 unreachable is
  currently false by construction — assert behaviour explicitly, and test
  remove-web-console-after-permanent-open.

## EMBER-NET-3 — 9090 closure is only proven on fresh installs; the 1.1→1.2 update path (both modes) has no firewall assertion

- Severity: **Medium**
- Confidence: **needs-runtime**
- Evidence:
  - Fresh-install check exists and passed in the source gate:
    `testing/install-tests/test-scripts/test-installed-boot.sh:91-97`
    (firewalld active, public zone lacks 9090, recweb socket enabled);
    gate report `20261221T092554Z-c0f734b9508b` cell
    `test-installed-boot ember ab desktop = pass`.
  - `docs/website/src/releases/limits.json:461` (`web-console-unverified`,
    `fixed_in: 1.2`): on 1.1 "firewalld opens 9090/tcp in the public zone;
    Removing `web-console` does not close the port."
  - Release claim: `docs/website/src/releases/emberos-1.2.json:23` "The web
    console port 9090 is closed in the public firewall zone instead of being
    opened automatically" and `:18,44` claim tested 1.1→1.2 updates in both
    install modes.
  - No update scenario asserts firewall state: `grep -rn "firewall|9090"
    testing/install-tests/src/scenarios/update.rs mutable_update.rs
    machine_state_update.rs` returns nothing; the `update` /
    `machine-state-update` / `mutable-update` cells in the source gate
    report pass without ever running `test-installed-boot.sh`'s EmberOS
    section.
  - A/B settings mechanics: `tools/recinit/src/installed.rs`
    `SETTINGS_SET_ASIDE` (lines ~100-110) does **not** include
    `firewalld/zones/public.xml`, so a copy in the shared settings upper
    (e.g. from any permanent zone edit on 1.1) shadows the new root's file
    indefinitely; whether 1.1's stock open zone lived in lower (closed on
    update) or was ever copied to upper is not established by any test.
    Mutable mode preserves `/etc` by design (release json `:43` "Your /home
    and the machine's own files in /etc stay") — same question, unproven.
- Impact / attack path: Systems upgraded from 1.1 — the exact population the
  headline fix is for — may keep 9090 open in the public zone after update,
  directly contradicting the release-notes claim, and nothing in the gate
  would catch it.
- Recommended fix: After a 1.1→1.2 update in both modes, assert
  `! firewall-cmd --zone=public --query-port=9090/tcp` and a failed external
  probe of 9090; decide explicitly whether a settings-upper public.xml that
  opens 9090 is admin intent (keep) or a 1.1 artefact (migrate/reset).

## EMBER-NET-4 — Effective sshd config is weaker than the marketed hardening: GSSAPI on, forwarding on, password auth with no key-only path

- Severity: **Medium**
- Confidence: **confirmed-by-artifact**
- Evidence:
  - The project's drop-in (`distro/builder/os-recipes/rpm-effects.rhai:163-173`,
    shipped as `/etc/ssh/sshd_config.d/10-hardening.conf` in the artifact
    rootfs) sets only: `PermitRootLogin prohibit-password`,
    `PasswordAuthentication yes`, `KbdInteractiveAuthentication no`,
    `PermitEmptyPasswords no`, `X11Forwarding no`, `MaxAuthTries 4`,
    `LoginGraceTime 30`, `ClientAliveInterval 300`, `ClientAliveCountMax 2`.
  - It does not set `AllowTcpForwarding`, `AllowAgentForwarding`,
    `GatewayPorts`, `PermitTunnel`, `MaxSessions`, `Banner`, or
    `AuthenticationMethods`. The shipped main config (extracted
    `openssh-server-9.9p1-34.el10_3.rocky.0.1` RPM from the artifact store)
    leaves all of these commented at OpenSSH defaults
    (`#AllowTcpForwarding yes`, `#AllowAgentForwarding yes`,
    `#Banner none`), and its `50-redhat.conf` sets
    `GSSAPIAuthentication yes` and `UsePAM yes` — inherited verbatim.
  - `testing/install-tests/test-scripts/test-installed-boot.sh:64-79`
    asserts exactly the nine drop-in values via `sshd -T`; nothing checks
    `gssapiauthentication`, `allowtcpforwarding` or `passwordauthentication`
    beyond the deliberate `yes`.
  - No key-only migration path exists in the install flow (no
    `authorized_keys` handling found in `tools/recstrap/src/bin/recsetup/`
    or the install TUIs; `sshd` appears only as an unticked service choice,
    `tools/tui/apps/install/boot-setup`), and nothing ever flips
    `PasswordAuthentication` off after a key is added. The deliberate
    password allowance is disclosed (`emberos-1.2.json:13`), but the
    mitigations (GSSAPI off, forwarding policy, key-only mode) are absent.
- Impact / attack path: When the user ticks `sshd` at install (the
  documented path, `docs/content/.../07-post-installation.ts:29`), every
  non-root account is password-authenticatable from any interface in the
  public zone, with GSSAPI as an additional unused-by-default auth method,
  and any authenticated (or password-guessed) low-privilege account can use
  the server as a TCP/agent-forwarding pivot into the LAN. `pam_faillock`
  (deny=5/unlock 900s, `rpm-effects.rhai:136-145`) bounds per-account
  guessing but also gives a LAN attacker a lock-the-admin denial of service
  shared across sshd, console and recweb `su`.
- Recommended fix: Add to `10-hardening.conf`: `GSSAPIAuthentication no`,
  `AllowTcpForwarding no` (or a documented `local`/jump-host choice),
  `AllowAgentForwarding no`, `GatewayPorts no`, `PermitTunnel no`; offer
  "key-only SSH" (install-time key paste or post-first-key-login switch to
  `AuthenticationMethods publickey`) in the boot step. Extend the
  `sshd -T` assertions to the full effective posture.

## EMBER-NET-5 — Public zone pre-opens mDNS (UDP 5353) on a server with no mDNS responder installed

- Severity: **Low**
- Confidence: **confirmed-by-code**
- Evidence:
  - `recipes/firewall.rhai:64-66` writes the same zone for every OS:
    `<service name="ssh"/>`, `dhcpv6-client`, **`mdns`**, `<forward/>`.
    The comment (`:58-59`) justifies mDNS for printers/avahi on desktops.
  - EmberOS default groups (`distro/variants/ember/distro.toml` desktop
    recipes + `recipes/*.pins` `[emberos]` sections) install no avahi and
    no nss-mdns (grep of ember pins: no `avahi`, no `nss-mdns`); base
    rootfs has no `systemd-resolved` unit at all (verified in artifact
    rootfs-source). The `mdns` firewalld service (extracted RPM) allows
    UDP 5353 to 224.0.0.251/ff02::fb.
  - `rpm-effects.rhai:189-195` puts `mdns4_minimal` in nsswitch for all
    systems (harmless while the module is absent).
- Impact / attack path: Today the hole leads nowhere (nothing listens), but
  the server ships with a multicast listener port pre-authorized: the first
  package that adds a responder (avahi, `mdns=any` in NM, printer sharing)
  is instantly LAN-reachable, contradicting the "refuses incoming
  connections except SSH and DHCPv6" server posture in
  `emberos-1.2.json:16` (which does list mDNS, but the need doesn't exist
  on this variant).
- Recommended fix: Branch the zone per-OS in `firewall.rhai configure()`
  (drop `mdns` for `emberos`), or document why a headless server needs it.

## EMBER-NET-6 — chronyd always enabled, binds UDP 123, trusts DHCP NTP; live session runs it with no firewall at all

- Severity: **Low**
- Confidence: **confirmed-by-artifact**
- Evidence:
  - `distro/builder/os-recipes/installed-system.rhai:97` enables `chronyd`
    on every systemd system; artifact rootfs
    `etc/systemd/system/multi-user.target.wants/chronyd.service` present.
  - Shipped `/etc/chrony.conf` (artifact): `pool 2.rocky.pool.ntp.org iburst`,
    `sourcedir /run/chrony-dhcp` (NM dispatcher `20-chrony-dhcp` feeds DHCP
    NTP options), `makestep 1.0 3`; server/auth hardening all commented out
    (`#allow`, `#minsources 2`, `#authselectmode require`, no `port 0`).
    `chrony_pools()` (`installed-system.rhai:475-484`) only rewrites
    Fedora's pool name, so it is a no-op here.
  - Public zone does not open UDP 123 (good), but the live installer
    session (`live-overlay.rhai` adds only the `network` group; no
    firewalld exists in live) runs chronyd exposed on the install LAN.
- Impact / attack path: No `allow` directive means chronyd should not serve
  time to peers, so current exposure is a bound UDP socket plus client
  surface. The sharper issue is integrity: a rogue DHCP server on the
  server LAN can feed NTP sources via `/run/chrony-dhcp`, and with
  `minsources` unset and stepping allowed, steer the clock — affecting TLS
  validity, log/audit timelines. Same trust class as DHCP DNS (inherent),
  but no warning or `minsources`/NTS guidance anywhere.
- Recommended fix: Add `port 0` + `bindcmdaddress 127.0.0.1` (client-only)
  to the shipped chrony.conf via the builder, consider `minsources 2`,
  and note DHCP-NTP trust in the server docs.

## EMBER-NET-7 — Network sysctl / NM / DNS / IPv6 posture is entirely inherited upstream default — nothing pinned, nothing tested

- Severity: **Low**
- Confidence: **confirmed-by-artifact**
- Evidence:
  - No Ember-authored sysctl: artifact `/etc/sysctl.d/99-sysctl.conf` is
    the empty `filesystem`-package stub; the only network settings come
    from systemd's `/usr/lib/sysctl.d/50-default.conf`
    (`net.ipv4.conf.*.rp_filter = 2` loose, `accept_source_route = 0`).
    No `ip_forward=0`, `accept_redirects=0`, `send_redirects=0`,
    `log_martians` or syncookie setting is asserted anywhere; forwarding
    being off rests on the kernel default (the `<forward/>` element in
    `firewall.rhai:66` mirrors upstream Rocky `public.xml` and is not
    itself an opener — verified against the extracted RPM, which also
    shows Ember's override correctly **dropping** upstream's `cockpit`
    service).
  - No NetworkManager config is written by builder or recipes
    (`recipes/network.rhai:63-75` only enables units; the NM RPM ships
    only commented defaults, no `conf.d` snippets — verified by
    extraction). DNS therefore uses NM's default plugin into
    `/etc/resolv.conf` from DHCP (no resolved/dnsmasq listener — good),
    IPv6 uses `auto` (SLAAC+DHCPv6, rogue-RA/DHCPv6 trust), DHCP hostname
    sending is upstream default.
  - Kernel (`distro/variants/_shared/kconfig:252-266,766-771,808,814`)
    builds nftables **and** legacy iptables/legacy xtables, bridge
    netfilter and WireGuard as modules — capability present, root-gated,
    acceptable, but worth stating.
  - Shipped `firewalld.conf` keeps `StrictForwardPorts=no`: if an admin
    later installs podman/docker via Recipe, published container ports are
    implicitly allowed through firewalld — untested, undocumented.
  - No test asserts `/proc/sys/net/ipv4/ip_forward`, `accept_redirects`,
    resolv.conf provenance, or the effective nft ruleset (only
    `firewall-cmd --query-*` config reads, `test-installed-boot.sh:94-95`).
- Impact / attack path: Each upstream default change (Rocky/systemd/NM
  rebase via `cargo xtask base lock`) silently changes the server's remote
  posture; the release claim of a "tested security baseline"
  (`emberos-1.2.json:13`) does not cover any of it.
- Recommended fix: Ship an explicit `sysctl.d` network baseline
  (forwarding off, redirects off, rp_filter strict-or-loose chosen
  deliberately) and an NM `conf.d` snippet stating intended DNS/IPv6
  behaviour; assert the values in `test-installed-boot.sh`.

## EMBER-NET-8 — Docs/test drift around exactly this area: stale gate comment, SSH-login implication, shallow firewall checks

- Severity: **Low**
- Confidence: **confirmed-by-code**
- Evidence:
  - `testing/gate.toml:35-38`: "Wanted, not yet a scenario: … port 9090 open
    on a fresh system and recweb installed…" — stale since the 1.2 closure
    change and since `test-installed-boot.sh:95` now asserts the opposite;
    the Ember desktop cell that runs it is at `gate.toml:45`.
  - `docs/website/src/releases/emberos-1.2.json:37`: "Log in at the text
    console or over SSH" — omits that sshd is off until ticked at install
    (`installed-system.rhai:94` "sshd is installed but starts only when the
    user enables it"; boot-step services default unticked). The docs-site
    pages state this correctly; the release notes do not.
  - Fresh-install firewall tests check config queries only
    (`test-installed-boot.sh:93-97`: enabled+active, `query-service=ssh`,
    `! query-port=9090`, recweb.xml exists, socket enabled). They do not
    check: default zone is public, the LAN interface is actually bound to
    it, mdns/dhcpv6 services present, `recweb` service absent from public,
    effective `nft list ruleset`, chronyd/sshd enablement state
    (`is-enabled`), or any external probe (connect to 22/9090/123 from the
    harness network expecting refuse/drop). The whole EmberOS server
    section is also skipped silently when `nmcli` is absent (`:89`).
- Impact / attack path: The places a human reads next (gate plan, release
  notes) describe the old/open posture; the automated evidence for the
  headline claim is thinner than the claim ("closed by default" is proven
  as config text under `firewall-cmd`, not as unreachable-from-the-LAN
  behaviour, and only on fresh installs — see EMBER-NET-3).
- Recommended fix: Update the gate comment; add "after enabling sshd" to
  the release-notes install step; extend `test-installed-boot.sh` with
  default-zone/interface-binding checks and an external probe from the
  test harness network.

---

## Verified correct

These checks passed against code and the shipped artifact; no finding:

- **9090 closed on fresh install (config level).** `recipes/firewall.rhai:56-67`
  writes `/etc/firewalld/zones/public.xml` with only ssh + dhcpv6-client +
  mdns services (no 9090, no recweb, drops upstream's `cockpit`), and
  `recipes/web-console.rhai` never adds 9090 to any zone (it only installs
  the `recweb` service *definition* and enables the socket). No builder or
  root-effects code opens the port (searched `distro/builder/`, `xtask/`).
  The prebuilt recweb archive in parts-server matches `tools/recweb/data/`
  byte-for-byte, including `recweb.firewalld.xml` (definition only).
- **Firewall basics sane.** Shipped `firewalld.conf` (Rocky RPM payload,
  kept by the `exists` check in `firewall.rhai:74-79`):
  `DefaultZone=public`, `FirewallBackend=nftables`,
  `ReloadPolicy=INPUT:DROP,FORWARD:DROP,OUTPUT:DROP`, `IPv6_rpfilter=strict`.
  `nftables.service` is not enabled by any recipe — no competing static
  ruleset. DHCPv6 service is narrowly scoped (UDP 546 to `fe80::/64`,
  extracted RPM).
- **sshd off by default on installed systems.**
  `installed-system.rhai:94-98` capability services are only
  `chronyd`+`auditd` (systemd); artifact rootfs wants-links contain no
  sshd (service or socket, despite `sshd.socket` existing in the package).
  `test-installed-boot.sh:52-54` asserts off→start→stop. Release live
  media likewise start no sshd and ignore `BOOT_INJECT`
  (`testing/install-tests/src/scenarios/release_media.rs:95-140`, gate cell
  pass) — the 1.0-era live-SSH limit does not apply to 1.2 media.
- **No default credentials or shared keys.** Root is locked (`!`) in the
  image (`installed-system.rhai:405-408`); install-time user passwords are
  user-chosen via `chpasswd` stdin (no hardcoded password found in
  recsetup/guest scripts); the image contains **no** `ssh_host_*` files
  (artifact `etc/ssh/` listing), keys are generated per machine only when
  sshd is enabled (`system-setup.sh:183-189`, systemd `sshd-keygen@`
  units shipped). recweb's TLS key likewise does not exist in the image:
  self-signed per-host certificate generated at first start into
  `StateDirectory=recweb` (mode 0700, `tools/recweb/src/server/tls.rs`),
  refuses to run as root, HTTPS on non-loopback, 4-second refusal delay
  with per-address attempt limits (`tools/recweb/README.md` "Signing in").
- **No stray listeners in the default set.** Enabled-at-boot inventory
  (artifact rootfs + all six default group recipes): auditd, chronyd,
  recguest (virtio-conditionally), dbus.socket (local), fstrim +
  recupdate-notice timers, man-db-cache timer, NetworkManager (+dispatcher,
  wait-online), firewalld, recweb.socket. No systemd-resolved unit exists
  in the base (no stub DNS listener; NM writes `resolv.conf` itself), no
  dnsmasq, no avahi, no cockpit, no rpcbind/CUPS. EmberOS network group is
  genuinely wired-only (`recipes/network.pins` `[emberos]` =
  NetworkManager + libnm + libndp; no wpa_supplicant/WiFi).
- **Banner hygiene.** `/etc/issue` is just `EmberOS \l` (no version,
  `installed-system.rhai:612`); sshd sends no pre-auth banner
  (`#Banner none` default, no `issue.net` written) — minimal disclosure,
  though see EMBER-NET-4 re: no legal banner.
- **IP forwarding off (by default, unpinned).** No `ip_forward` setting in
  any shipped sysctl file or builder recipe (grep of artifact rootfs);
  `<forward/>` in the zone mirrors upstream and adds no masquerade rule.
  (Unpinned-ness is EMBER-NET-7, not a current exposure.)

---
*End of report. Method: source + artifact inspection only; extracted RPMs
(firewalld 2.4.3, NetworkManager 1.58.0, openssh-server 9.9p1, nftables
1.1.5, recweb prebuilt) from the shipped release parts to verify shipped
configs/units rather than trusting recipe comments.*
