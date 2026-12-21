# EmberOS 1.2 serial 3 — Auditor 17: base rootfs, OS contract, default runtime state

Scope: Rocky 10.3 base lock/packages, absence of dnf, systemd enabled units,
os-release/branding, rootfs immutability surface, /etc+/var handling, tmpfiles,
journald, zram, timezone/locale, CA trust, crypto-policies, hostname/machine-id,
accounts, sudo-rs/sudoers, default target, getty, sshd-off, firewall/auditd,
residual packages/scripts, /var/run links, hwdb, and shipped-vs-declared match.
Date: 2026-12-21. Repo read: `/home/vince/Projects/lev-wt/final` (4daac15f;
release built from c0f734b9 — the three intervening commits are docs-only).
Artifacts read: `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`
(`base.tar.zst`, `filesystem.erofs`, `rootfs-source/`, `release.json`, `sources.json`).
No builds/VMs run; runtime claims marked needs-runtime.

Summary: the shipped rootfs matches its declarations unusually well (lock,
os-release, enabled units, accounts, audit/CA/hwdb emulation all verified below).
No Critical/High in this area. One Medium (missing polkit daemon) and several
Low declaration/artifact mismatches.

---

## EMBER-ROOTFS-1 — No polkit daemon anywhere, while polkit-mediated admin tools and policies ship

- Severity: Medium
- Confidence: needs-runtime (absence confirmed-by-code + confirmed-by-artifact)
- Evidence:
  - `grep -ci polkit distro/builder/os-recipes/sources/ember-rpm-lock.rhai
    distro/builder/os-recipes/sources/ember-rpm-desktop-lock.rhai` → `0` / `0`
    (169 base + 34 desktop/server packages; neither lock contains polkit/polkit-libs).
  - Artifact has the policy XML but no daemon: `rootfs-source/usr/share/polkit-1/actions/`
    contains `org.freedesktop.hostname1.policy`, `.timedate1.policy`, `.locale1.policy`,
    `.login1.policy`, `.systemd1.policy`, `io.systemd.credentials.policy` (from systemd);
    `ls rootfs-source/usr/lib/polkit-1` → No such file; `dump.erofs --path=/usr/lib/polkit-1/polkitd
    overlayfs.erofs` fails. Server set adds firewalld's policy too.
  - `recipes/firewall.rhai:71-75` explicitly assumes a polkit daemon:
    "the polkit rules under which an administrator's password allows a change:
    without that file polkit does not know the actions firewalld asks it about."
  - `recipes/network.rhai` emberos packages = `["NetworkManager"]` only; nmcli
    connection changes for non-root are polkit-mediated via NM's D-Bus service.
- Impact: a wheel administrator (the only human account class; root is locked)
  running `hostnamectl set-hostname`, `timedatectl set-ntp`, `localectl`,
  `nmcli connection modify`, or `firewall-cmd` as themselves gets an
  authentication failure (no polkit daemon to answer the agent challenge)
  instead of a password prompt. Everything works only via `sudo`/root. On a
  headless server whose premise is agent+admin administration, any tooling
  that runs as the admin user and uses these D-Bus paths breaks in a way that
  looks like a permissions bug, not a missing package.
- Fix: add `polkit` (and its libs) to `[sources.rootfs_source.base].packages`
  in `distro/variants/ember/distro.toml` (or to the network/firewall group
  seeds), rerun `cargo xtask base lock ember`, and ship the usual
  wheel-admin rule. If root/sudo-only administration is intended, state it in
  distro.toml/docs and remove the firewall recipe's polkit assumption.

## EMBER-ROOTFS-2 — dracut ships in full although the builder asserts "there is no dracut"

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - `distro/builder/src/microcode.rs:74`: "no dracut, no late loading" (Ember branch).
  - Declared `microcode_ctl` hard-requires it: `rpm -qp --requires
    .artifacts/rpm-cache/rocky-10.3/microcode_ctl-20260812-1.el10.noarch.rpm`
    includes plain `dracut`. Lock row
    `distro/builder/os-recipes/sources/ember-rpm-lock.rhai:46`
    (`dracut-107-11.el10`).
  - Artifact: 392 metadata entries under `usr/lib/dracut/` plus `usr/bin/dracut`
    (~1.5 MiB), `usr/lib/kernel/install.d/50-dracut.install`, and
    `dracut-shutdown.service` vendor-enabled via
    `usr/lib/systemd/system/sysinit.target.wants/` in the tree. The installed
    initramfs is built by recinit (`microcode.rs` assembles `microcode.img`
    itself), not by dracut.
- Impact: two initramfs mechanisms coexist on the installed system. A root (or
  anything running `kernel-install`) can generate a dracut initramfs that the
  recinit boot flow (`dm_change` drop-in, unmount-settings, recab slots) was
  never designed around. Also dead weight and a false statement in the builder
  source that future maintainers will trust.
- Fix: treat `dracut` as satisfied elsewhere for `microcode_ctl` (the
  `assumed_capabilities`/`provided_elsewhere` mechanism in
  `xtask/src/tasks/base.rs:642-646`), or strip dracut's payload in
  `rocky-rpm-package-effects.rhai` like sudo's C programs are stripped; correct
  the microcode.rs comment either way.

## EMBER-ROOTFS-3 — Build-tooling dotfiles ship at `/` in the EROFS and base.tar, and are copied to installed roots

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - `dump.erofs --path=/.recipe-target-metadata.json filesystem.erofs` →
    regular file, 3,276,810 bytes, 0644, root:root (full inventory: every
    path's mode/owner/sha256). `/.live-payload-role` (7 bytes, "rootfs") also present.
  - Same two files head `tar --zstd -tf base.tar.zst`.
  - `tools/recstrap/src/bin/recstrap/rootfs.rs:252-370` (`walk_erofs`) copies
    every EROFS entry with no skip list, so both files land on installed roots.
  - `tools/recipe/src/release.rs:24-33` excludes `.recipe-target-metadata.json`
    from the base receipt but not `.live-payload-role`; the shipped receipt
    `usr/lib/recipe/system.json` indeed lists `.live-payload-role` as the first
    base-owned file. `tools/recinit/src/live.rs:102-105` calls the role file a
    leftover protocol ("these go once it [the builder] stops importing them");
    the builder still writes it at `distro/builder/src/pipeline/products.rs:195-197`.
- Impact: every installed EmberOS (A/B read-only root included, where root
  cannot delete them) carries a world-readable 3.3 MB build manifest at `/`
  disclosing the complete file inventory/hashes, plus a dead marker file.
  FHS pollution; ~0.7 MB compressed in every image.
- Fix: exclude both files when packing the install EROFS/base.tar (keep the
  manifest in builder staging only), or strip them in recstrap's extraction;
  add `.live-payload-role` to the release.rs exclusion list meanwhile.

## EMBER-ROOTFS-4 — Hand-replicated systemd presets silently drop upstream-preset units, undocumented

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - `distro/builder/os-recipes/rpm-effects.rhai:82-106` (`presets()`) installs
    only five links (user dbus.socket/service, remote-fs, remote-cryptsetup,
    systemd-pstore) as "the units Fedora's and systemd's presets enable …
    that a user would miss".
  - The shipped vendor preset `usr/lib/systemd/system-preset/90-systemd.preset`
    also enables `systemd-boot-update.service`, `systemd-sysext.service`,
    `systemd-network-generator.service`, `systemd-userdbd.socket`,
    `getty@.service`, `machines.target` — of which boot-update exists in the
    tree but is not enabled (covered deliberately by `recboot-refresh.service`),
    while sysext, network-generator, userdbd and `microcode.service`
    (late microcode reload, `WantedBy=basic.target`) are present in
    `usr/lib/systemd/system/` and enabled nowhere (checked against every
    `.wants` link in `.recipe-target-metadata.json`). Rocky's distro preset
    (90-default.preset, normally from `rocky-release`) is absent entirely —
    `rocky-release` is excluded via `provided_elsewhere`
    (`distro.toml:96`) — and only `capability_services` (chronyd, auditd,
    `installed-system.rhai:95-98`) substitutes for it. `smartd.service` is
    likewise shipped-but-disabled.
  - No mention of sysext/network-generator/userdb/late-microcode/smartd in
    `distro/variants/ember/distro.toml` or its README.
- Impact: silent feature absence vs a stock Rocky 10 server: sysext images in
  `/etc/extensions` are ignored, kernel-cmdline `ip=` networking is ignored
  (no networkd anyway), userdb/homed lookups do nothing, late microcode
  reload never runs (early loading carries it), SMART daemon off. Each may be
  intentional, but none is declared; an operator migrating from Rocky has no
  way to discover the omissions except by reading the builder.
- Fix: add an explicit allowlist/comment in `distro.toml` (or the preset
  function) naming each present-but-disabled preset unit and why; consider
  enabling `microcode.service` and `smartd.service` on a server SKU.

## EMBER-ROOTFS-5 — `/etc/system-release` (and `redhat-release`) declared provided-elsewhere but never written

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence: `distro/variants/ember/distro.toml:96`
  `provided_elsewhere = ["system-release", "system-logos"]`; no
  `system-release` package in the lock (excluded from the index,
  `xtask/src/tasks/base.rs:585-592`); tree metadata: `etc/system-release`
  ABSENT, `etc/redhat-release` ABSENT. `installed-system.rhai:296-299`
  (`identity()`) writes only `usr/lib/os-release` + the `/etc/os-release`
  symlink. No base script references `system-release` (grep over
  `usr/lib/systemd`, `usr/libexec`, `etc` — empty).
- Impact: RHEL-family tooling/agents/installers that probe the classic
  `/etc/system-release` find nothing; only os-release (`ID=emberos`) identifies
  the system. Cosmetic for the OS itself, a compat gap for third-party software
  installed via Recipe that follows Rocky conventions.
- Fix: in `identity()` also link `/etc/system-release → ../usr/lib/os-release`
  (Rocky's layout) and optionally `/etc/redhat-release → system-release`.

## EMBER-ROOTFS-6 — Shipped sudoers is C sudo's file, but the binary is sudo-rs; wheel rule duplicated

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - `distro/builder/os-recipes/sudo.rhai:11-16` keeps the Rocky `sudo`
    package's `/etc/sudoers`, `/etc/sudoers.d`, `/etc/pam.d/sudo*` and deletes
    the C programs; `/usr/bin/sudo` is sudo-rs 0.2.16
    (`sudo-rs/metadata.rhai:11`, sha256-pinned archive line 19), mode 0o4111.
  - Artifact `etc/sudoers` is Rocky's verbatim file: `%wheel ALL=(ALL) ALL`
    plus C-sudo-only `Defaults` (`!visiblepw`, `always_set_home`,
    `match_group_by_gid`, `always_query_group_plugin`, long `env_keep` lists)
    and commented aliases naming absent binaries (`/usr/bin/dnf`, `/bin/rpm`).
    `etc/sudoers.d/10-wheel` repeats the grant (`%wheel ALL=(ALL:ALL) ALL`),
    both password-required.
  - Not broken: gate runs sudo-rs `visudo -c`
    (`testing/install-tests/test-scripts/runtime.sh:13`) and password sudo
    tests (`test-scripts/session.sh:111-123`).
- Impact: sudo-rs silently ignores the C-only Defaults; an operator editing
  sudoers by C-sudo semantics (e.g. expecting `always_set_home` behaviour)
  is misled. Duplicate wheel rules invite edit-one-miss-one mistakes.
  (Also present by design: `etc/sudoers.d/recipe-ginux` grants wheel a
  NOPASSWD, command-scoped rule for Recipe's Ginux guard — wheel already has
  full sudo, and the file's own header discloses the residual risk.)
- Fix: ship a trimmed sudoers written for sudo-rs (drop C-only Defaults and
  stale aliases, keep one wheel rule in `10-wheel`).

## EMBER-ROOTFS-7 — Cross-distro residue: Fedora/RPMFusion/Valve keys and dnf configs ship with no dnf/rpm binary

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - No package-manager binary exists: metadata and `dump.erofs --path=` agree
    `usr/bin/dnf`, `usr/bin/rpm`, `usr/bin/yum` ABSENT (claim in
    `docs/product-handoff.md:129` holds for binaries).
  - But the tree ships `etc/dnf/protected.d/{setup,sudo,systemd}.conf`,
    `usr/lib/rpm/macros.d/{macros.pam,macros.pkgconf,macros.vim}`,
    `etc/crypto-policies/back-ends/rpm-sequoia.config`, and Recipe generator
    trust material for other distros:
    `usr/share/recipe/sources/levitate/generators/keys/RPM-GPG-KEY-fedora-45-primary`,
    `RPM-GPG-KEY-rpmfusion-free-fedora-2020`, `valve-steam.gpg`.
- Impact: inert today, but a Rocky-based production system carrying a 2020
  RPMFusion key and Fedora keys as staged trust material is misleading
  residue; if a levitate-source generator is ever invoked on EmberOS the
  keys are the only thing standing between it and Fedora packages.
- Fix: stage only emberos-relevant generator keys into the Ember rootfs;
  drop `etc/dnf/protected.d` and rpm macro droppings in the Rocky
  package-effects step (no rpm/dnf binary will ever read them), or comment
  why they stay.

## EMBER-ROOTFS-8 — Vestigial `systemd-oom` account with no oomd; smartd disabled with mail alerts to no MTA

- Severity: Info
- Confidence: confirmed-by-artifact
- Evidence: `rocky-rpm-package-effects.rhai:29-36` fabricates sysusers lines
  for `utempter` and `systemd-oom` (Rocky scriptlet accounts). Artifact
  `/etc/passwd`: `systemd-oom:x:996:999:…:/:/sbin/nologin` (uid≠gid) while no
  `systemd-oomd` binary/unit exists in the tree (Rocky splits it into a
  package not in the lock). `smartd.service` ships disabled;
  `etc/sysconfig/smartmontools` sets `smartd_opts="-q never --capabilities=mail"`
  but there is no sendmail/MTA in the base.
- Impact: dead account (harmless, locked); if an admin enables smartd,
  mail alerts silently go nowhere. uid/gid mismatch is cosmetic.
- Fix: drop the oom sysusers fabrication (keep utempter, which libutempter
  uses), or note it; point smartd alert capability at a configured command.

## EMBER-ROOTFS-9 — chrony keeps Rocky's unauthenticated pool; the Fedora-pool rewrite does not apply

- Severity: Info
- Confidence: confirmed-by-artifact
- Evidence: `installed-system.rhai:475-484` (`chrony_pools`) replaces only
  `fedora.pool.ntp.org`. Artifact `etc/chrony.conf` (Rocky package file):
  `pool 2.rocky.pool.ntp.org iburst`, `makestep 1.0 3`, sourcedir from DHCP,
  `#authselectmode require` commented, no `minsources`.
- Impact: the comment's privacy rationale ("does not poll Fedora's pool …
  tells pool operators every installed system's address") applies equally to
  Rocky's pool subdomain. Time is unauthenticated NTP from effectively a
  single selected source after the first steps — stock Rocky default, but
  noting it for a production-server claim. (Known-limit adjacency: disclosed
  limits do not mention time-source trust.)
- Fix: if the pool-rewrite rationale is policy, rewrite `2.rocky.pool.ntp.org`
  to `pool.ntp.org` too; otherwise adjust the comment to say Rocky upstream
  is intended. Consider `minsources 2`.

---

## Verified correct

Lock & provenance
- 57 declared packages (`distro.toml:97-174`) close over hard Requires to the
  169-row Rocky 10.3 lock (`sources/ember-rpm-lock.rhai:1-8`, locked 2026-12-21,
  BaseOS+AppStream `pub/rocky/10.3`, per-RPM sha256 + release-key check);
  closure logic is strong-requires-only with rich-dep handling
  (`xtask/src/tasks/base.rs:670-778`). All 169 lock names appear in
  `sources.json` (complete=true; 203 incl. 34 desktop rows).
  `verify_composed` (`package-effects.rhai:32-48`) refuses any composed tree
  whose per-package digests differ from the lock, in order.
- Shipped `base.tar.zst` sha256
  `a2bc9522…9b0` equals `release.json` exactly (recomputed). Builder refuses a
  rootfs whose `/etc/os-release` differs from the contract
  (`products.rs:216-229`, `check_installable`) — and the artifact matches
  (`source.rs:30-63` generator vs `usr/lib/os-release`: EmberOS, ID=emberos,
  VERSION_ID 1.2, LOGO, SUPPORT_END=2027-07-01 per `distro.toml:25`, REC_*
  profile lines rpm/systemd/glibc/sudo/none/lts/dark).

Identity, branding, defaults
- Branding: `distributor-logo-emberos` icons (16×16 + scalable, dark tone)
  installed by `installed-system.rhai:522-550`; no wallpaper on headless;
  no Rocky/CentOS paths in the tree except systemd's own
  `libsystemd-*-257-33.el10.rocky.0.1.so` filenames.
- Default target: `etc/systemd/system/default.target → multi-user.target`
  (headless branch `installed-system.rhai:106-114`). Getty: only
  `getty@tty1` eagerly linked; tty2–6 via logind NAutoVTs; serial getty only
  when the cmdline names the port (`installed-system.rhai:151-167`), and
  installed/live entries carry `console=ttyS0,115200n8` first
  (`distro/builder/src/release.rs:69-76`).
- sshd off by default: no `sshd.service`/`sshd.socket` link in any `.wants`
  dir in etc or usr/lib (full `.wants` enumeration, 92 links, matches
  declarations). When enabled, hardening drop-in sorts first
  (`rpm-effects.rhai:156-174`: prohibit-password root, PermitEmptyPasswords
  no, X11Forwarding no — verified it precedes `50-redhat.conf`'s `yes` under
  sshd first-value-wins, MaxAuthTries 4, grace 30s, client-alive limits);
  host keys are generated only on enable (`system-setup.sh:181-190`), none shipped.
- Enabled boot set in artifact is exactly: auditd, chronyd (capability
  services), recguest (ConditionPathExists virtio port), dbus.socket
  (system+user), remote-fs/remote-cryptsetup, systemd-pstore,
  ca-trust-anchors, fstrim.timer, recupdate-notice.timer, getty@tty1 —
  plus systemd's own vendor links under `usr/lib`.

Accounts, machine identity, locale/time
- Root locked: `etc/shadow` root `!`, system accounts `*`/`!*` locked,
  `lock_root` (`installed-system.rhai:405-408`) also empties machine-id
  (mode 0444 in metadata). Sysusers emulation (`rpm-effects.rhai:455-516`)
  creates chrony/dbus/sshd/systemd-coredump/systemd-journal correctly;
  service dirs owned right (`var/lib/chrony` 0750 chrony:chrony).
  Modes: shadow/gshadow 0600, sudoers* 0440, audit rules 0640.
  No ssh_host/private keys anywhere; world-writable only `/tmp`, `/var/tmp`
  (sticky); setuid set is the stock Rocky minimal list (su/passwd/mount/
  umount/chfn/chsh/newgrp/gpasswd…, sudo 0o4111, dbus-daemon-launch-helper
  0o4750 root:dbus, utempter setgid) and file caps only on
  arping/clockdiff/newuidmap/newgidmap.
- No `/etc/hostname`, no `/etc/localtime`, empty machine-id in the base —
  all seeded per-machine at install by `recipe-system-setup`
  (`system-setup.sh:60-63` timezone link, `:114-128` hostname+hosts,
  `:158-180` machine-id via systemd-machine-id-setup, refusing to invent
  one on read-only /etc). Absent localtime ⇒ UTC until the installer sets
  it (sane server default). LANG=C.UTF-8 (`installed-system.rhai:616`);
  glibc-all-langpacks archive present with the duplicate `.real` hardlink
  removed (`rpm-effects.rhai:260-266`); pwquality defaults apply
  (dictcheck on, cracklib-dicts shipped), faillock deny=5/unlock=900 in the
  generated PAM stack (`rpm-effects.rhai:136-149`), matching the artifact
  `etc/pam.d/system-auth`.

Runtime state
- journald: drop-in `Storage=persistent, SystemMaxUse=500M,
  SystemKeepFree=1G`; `/var/log/journal` 2755 root:systemd-journal with
  tmpfiles keep rule (`installed-system.rhai:228-242`). STATE partition
  minimum is 8 GiB (`tools/recpart/src/types.rs:229`), so the caps fit.
- zram: `/usr/lib/systemd/zram-generator.conf` = min(ram,8192), zstd,
  priority 100 (`installed-system.rhai:486-500`); hibernation disabled via
  sleep.conf.d — consistent, no resume device promised.
- tmpfiles: only `etc/tmpfiles.d/sshd-local.conf` (`d /run/sshd 0755`)
  added in /etc; vendor files intact (incl. `etc.conf` factory copies,
  `home.conf` Q on the `/home → var/home` symlink).
- /var/run → ../run and /var/lock → ../run/lock restored after moving the
  packages' real `/var/run/*` dirs to `/run` (`rpm-effects.rhai:71-80`);
  artifact links verified. Merged-usr links, `/home → var/home` symlink,
  var/cache+var/log emptied of build litter (`package-effects.rhai:72-78`).
- CA trust: build-time `update-ca-trust extract` emulation
  (`rpm-effects.rhai:321-417`) with script-shape assertions; artifact has
  non-empty `pem/tls-ca-bundle.pem`, `ca-bundle.crt` symlink, 238 hash
  links in `/etc/pki/tls/certs`. Boot-time anchor unit is conditional on a
  non-empty anchors dir and writable /etc (`installed-system.rhai:454-469`).
  Crypto-policies DEFAULT: `config`+`state/current`+all required back-end
  links (opensslcnf/gnutls/nss/krb5/openssh/opensshserver) present
  (`rpm-effects.rhai:214-232`).
- hwdb: `/usr/lib/udev/hwdb.bin` compiled in the tree (0444, 13.8 MB)
  via the tree's own loader (`rpm-effects.rhai:241-251`); root-effects
  rebuilds it at the systemd-preferred path after group installs
  (`root-effects.rhai:253-263`).
- auditd: baseline rules from `audit-rules.rhai:11-34` are generated into
  `etc/audit/audit.rules` exactly (verified byte content in artifact),
  with the Rocky augenrules path tolerated (`rpm-effects.rhai:277-298`);
  auditd enabled, audit-rules pulled via Wants.
- Per-machine files correctly absent from base (fstab, crypttab,
  resolv.conf, ld.so.cache, hostname, localtime) — generated at install;
  `tools/recipe/src/release.rs:64-80` MACHINE_FILES matches.
- Bare base has no NIC/DNS/firewall by design: NetworkManager+firewalld
  arrive with the default server set installed by recsetup at install time
  (`tools/recstrap/src/bin/recsetup/plan.rs:270-356` default_set;
  `recipes/firewall.rhai:15-18,60-68` public zone = ssh/dhcpv6/mdns only,
  web-console 9090 closed by default). A base-only/manual install is
  console-only until the set is applied — never silently network-exposed
  with sshd off. sudo-rs is pinned (0.2.16, sha256) and gate-tested.
