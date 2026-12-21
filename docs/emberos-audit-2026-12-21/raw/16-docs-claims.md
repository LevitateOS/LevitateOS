# EmberOS 1.2 serial 3 — docs / release-notes / limits / security-claims audit

Scope: auditor 16. Public documentation in `/home/vince/Projects/lev-wt/final/docs/website`,
`/home/vince/Projects/lev-wt/final/docs/content`, `docs/support-policy.md`, `SECURITY.md`,
compared against implementation, the release artifact
`.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/release.json`, and the release-level
gate report `20261221T092554Z-c0f734b9508b/report.json` (34 cells, pass) plus the published-level
report `20261221T123018Z-6a57d389524d/report.json` (2 cold-fetch cells, pass).
Date: 2026-12-21. Read-only; no builds or VM runs.

Known disclosed limits from CONTEXT.md were treated as findings only where the disclosure is
wrong, missing from the place a reader reaches first, or contradicted elsewhere.

---

## EMBER-DOCS-1 — "First production release" label is unqualified where it is repeated

- Severity: High
- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - Label repeated without adjacent qualification: `docs/website/src/releases/emberos-1.2.json:10`
    ("1.2 is the first production release…"), `SECURITY.md:5`, `docs/support-policy.md:9`,
    `docs/content/src/content/04-architecture/05-emberos.ts:10`, and as the H1/meta label via
    `docs/website/src/lib/releases.ts:52` (`releaseLabelOf` → "production release" whenever the
    `preview` limit is absent, `:69-71`), rendered at `ReleaseNotesPage.astro:25,68`.
  - Same release, signed manifest `release.json` in
    `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`: `"verification.hardware":
    {"records":"missing","machines":["intel-server","amd-server"], …}` (published with
    `--allow-missing-hardware`, VM-only), `keys` contains only `2026-11` (no root key).
  - Limits that remain on this "production" release (`emberos-1.2.json:47-57`):
    `uefi-only`, `secure-boot-off`, `vm-only`, `hardware-unverified`, `no-revocation`, `no-mac`,
    `daily-check`, `network-for-desktop`, `ember-1.0-installer`.
  - The docs themselves describe the isolation layer under Recipe as a research prototype:
    `docs/content/src/content/02-package-manager/03-how-recipe-keeps-a-build-contained.ts:141`
    ("not ready for production workloads", quoting upstream Ginux), while
    `docs/website/src/components/pages/EmberHomePage.astro:24` simplifies this to "builds run
    isolated away from the host."
  - Mitigation present: the release-notes page does render a Known limits panel
    (`ReleaseNotesPage.astro`, `limits` section) and the download page links to it
    (`DownloadPage.astro:144` "All known limits"). The short "Before you install" list
    (`beforeLines`, `releases.ts`) surfaces only limits that define a `before` block in
    `limits.json` (for Ember: `vm-only`, `ember-1.0-installer`, `no-mac`); `no-revocation`,
    `hardware-unverified` (full text), `daily-check` and `uefi-only` appear only behind the link.
- Impact / attack path: a server operator reading the hero/labels in SECURITY.md, support policy,
  home or download page is invited to treat this as a generally production-ready server OS, while
  it has never run on physical server hardware, cannot revoke a compromised signing key, has no
  MAC policy, and must boot with Secure Boot off and unsigned boot files. The qualification exists,
  but only in a lower panel / behind a link — the production claim travels without it (search
  snippets, meta description `ReleaseNotesPage.astro:59`, and the H1).
- Recommended fix: qualify the label at every repetition, e.g. "first production release —
  VM-tested only; no real-server hardware records". Add `before` lines for `hardware-unverified`
  and `no-revocation` in `limits.json` so the download page's pre-install list carries them.
  Soften `EmberHomePage.astro:24` to match the detailed Ginux page.

## EMBER-DOCS-2 — Plain-text release signing key is absent from the public limits

- Severity: High
- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - `SECURITY.md:31` discloses it honestly: key `2026-11` "is a plain file on the owner's
    machine; releases 1.1 and 1.2 are signed with it… has not happened as of 1.2."
  - No corresponding limit: `docs/website/src/releases/limits.json` has no plain-key entry at all
    (grep: no `plain` limit id), and `emberos-1.2.json:47-57` lists nine limits, none for key
    custody. The release-notes page therefore shows no plain-key caveat; its verify section
    (`ReleaseNotesPage.astro:112`) says only "Every release asset is cryptographically signed"
    against `2026-11.pub`. The download page's signature instructions
    (`DownloadPage.astro` `signatureCommand`) likewise present verification as proof of origin
    with no custody caveat.
  - Artifact confirms single-key trust: `release.json` `keys:[{name:"2026-11",role:"release"}]`;
    `distro/keys/release/` holds only `2026-11.pub` (no `*.root.pub`).
  - Internal plan slipped without a public limit recording it: `docs/release-keys.md:236-237`
    still plans root key + encrypted key in "the first release after 1.1"; that release (1.2, for
    Ember and LevitateOS) shipped neither. `SECURITY.md:36` says the root key "comes in a release
    after 1.1" — 1.2, the first such release, did not bring one.
- Impact: theft/copy of that one plain file (owner machine, shell as owner, backup) yields
  permanent signing ability for every 1.0/1.1/1.2 system, and with no root key (see
  `no-revocation`, `limits.json:466-474`) there is no in-band way for installed systems to refuse
  it. Users verifying downloads per the website are told the signature proves origin, but the
  strength of that proof depends entirely on custody of an unencrypted file — undisclosed on the
  pages that instruct verification.
- Recommended fix: add a `plain-key` (or extend `no-revocation`) limit to `limits.json` for
  `emberos` (and the other OSes), include it in `emberos-1.2.json` `limits` (via
  `added_after_release` if the release is already published, so the date is honest), and add one
  sentence to the verify sections. Update `SECURITY.md:36` / `docs/release-keys.md` "where things
  stand" to state plainly that 1.2 still shipped plain with no root key.

## EMBER-DOCS-3 — Updating page and agent page still say EmberOS updates / recmcp are untested

- Severity: Medium
- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - `docs/content/src/pages.ts:31-32` (`UPDATE_STATUS.emberos`): "Updating EmberOS has never
    been run in our tests: 1.1 is its second release, and the update from 1.0 has not been
    tested. Until it has, you may need to reinstall…". This string is rendered on the Updating
    page (`08-updating.ts:17`). The comment at `pages.ts:21-24` explicitly says it must be kept
    in sync with the `update-untested` limit "once a recorded `update` scenario run proves the
    path" — that sync was not done.
  - Contradicted by: `emberos-1.2.json:18,44` (1.1→1.2 tested both modes; 1.0 tested with harness
    workaround), `limits.json:266-290` (`update-untested` `fixed_in.emberos: "1.2"`),
    `SECURITY.md:5`, `docs/support-policy.md:9,54`, and gate evidence: update A/B run
    `A2cymLsfBJ4xx8sq` / mutable `A2d3EW7QJ2tUIafu` manifests record both `emberos-1 (1.0)` and
    `emberos-2 (1.1)` updating to serial 3 with changes kept.
  - Same class: `07-post-installation.ts:16` appends "On EmberOS 1.1 this agent flow has not
    yet been run on an installed system" to every EmberOS post-installation page, while
    `emberos-1.2.json:17` claims recmcp agent flow is now test-covered on EmberOS and the gate
    cell `recmcp-one-root` passed (`A2d57HaSuFNfpIof`, evidence: install/remove via agent grant,
    restart refused-then-allowed).
- Impact: the main Updating guide for a production server OS tells its readers updates may not
  exist and to prepare to reinstall — the opposite of the release notes. Readers who believe it
  will reinstall (downtime, migration risk) or defer security updates; readers who notice the
  contradiction lose trust in the tested/untested labelling everywhere else.
- Recommended fix: rewrite `UPDATE_STATUS.emberos` to the tested facts (1.1→1.2 both modes;
  1.0 only for hand-finished installs, per `ember-1.0-installer`), drop or re-date the
  post-installation recmcp sentence, and regenerate `docs/content/src/generated/index.ts` /
  llms text that embed these strings (grep hits at `generated/index.ts`).

## EMBER-DOCS-4 — Boot-option migration after update is only in the release notes, not the Updating guide

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - Correct disclosure exists once: `emberos-1.2.json:45` — "An update keeps the boot options of
    the system it came from; add `audit=1 lockdown=integrity` to the entry's `options` line
    under `/boot/loader/entries/`…".
  - Implementation confirms inheritance: A/B `tools/recab/src/boot.rs:653` `install_boot_files`
    writes the new root's entry with `&entry.options()` of the old root; mutable
    `tools/recupdate/src/boot.rs:436` writes the new entry with `self.booted.options()`
    (header comment `:14-15` "with the kernel options of the [booted entry]").
  - Fresh-install defaults come from `tools/recstrap/src/bin/recsetup/plan.rs:924-941`
    (`audit=1` for all; `lockdown=integrity` when `Desktop::None`).
  - The Updating guide (`08-updating.ts`, A/B and Mutable sections, `:50-113`) never mentions
    boot options, audit, or lockdown. `docs/support-policy.md:9` and `SECURITY.md:5` say 1.1
    "updates to 1.2 cleanly" / "is tested" with no boot-option caveat. No docs page documents
    verifying (`/proc/cmdline`) or opting out (`lockdown=none`, mentioned only at
    `emberos-1.2.json:14`) — grep for `lockdown` in `docs/content/src/content/01-getting-started/`
    finds only the Secure Boot answer at `09-troubleshooting.ts:147`.
- Impact: every 1.1→1.2 (or 1.0→1.2) updater who follows the Updating guide boots the new
  release **without** `audit=1` and without integrity lockdown, while the release notes advertise
  both as the "security baseline" of the installed system (`emberos-1.2.json:13-14`) and the
  architecture page says the base "starts with kernel auditing enabled from boot" and "integrity
  lockdown on installed systems" (`05-emberos.ts:55`) with no fresh-vs-updated distinction.
  The silently-absent baseline is exactly the kind of gap an attacker or auditor relies on.
- Recommended fix: add the boot-options step (edit each entry used, including safe/shipped
  variants if used; verify with `grep audit=1 /proc/cmdline` and
  `cat /sys/kernel/security/lockdown`) to `08-updating.ts` for the EmberOS case, and qualify
  `05-emberos.ts:55` and support-policy/SECURITY "updates cleanly" with "keeps your boot options".

## EMBER-DOCS-5 — Privacy page is inaccurate for EmberOS in four places

- Severity: Medium
- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - Revocation fetch claimed but not performed on EmberOS 1.2:
    `docs/website/src/components/pages/PrivacyPage.astro:62` — daily HTTPS requests for the
    channel "and the list of withdrawn signing keys". Code: `tools/recupdate/src/trust.rs:375-381`
    — if no key in the folder has `root` role, `checked=true` with note "this base carries no
    root key, so no list of withdrawn keys can apply to it" and **no fetch** of
    `channels/revoked.json` (`:26,384-386` fetch only in the root-key branch). Ember 1.2 carries
    no root key (artifact `release.json` keys). `SECURITY.md:43` ("it fetches it on every check")
    has the same overstatement, though `:49` then admits 1.1/1.2 systems get no list.
  - Desktop-only connections presented as the installed systems' list on the EmberOS flavour
    page: `PrivacyPage.astro:73-89` (avahi "Local network announcements (desktop)", Firefox start
    page, Firefox services) is unconditional except for the container flavour (`:48-54`).
    EmberOS has no desktop/Firefox in its default set (`distro/variants/ember/distro.toml`
    `[desktop] recipes`), and avahi is only pulled in by the desktop `printing` recipe
    (`recipes/printing.rhai:41-42`), not by Ember's network/firewall groups
    (`recipes/network.rhai`, `recipes/firewall.rhai`). A released-rootfs enabled-units listing
    shows no avahi/Firefox units.
  - Self-contradiction: `:92` "Nothing goes online until you act" (in "Anything else") sits
    under the daily release check and always-on time sync declared at `:62-70`.
  - `check = off` persistence contradicted within one page: `:98` "A release update writes the
    system's own files again, so each command may come back: check after updating" vs `:100`
    "A release update keeps this file, as does `recab copy`, so the setting lasts." Code/docs
    agree with `:100` for this file (`tools/recupdate/README.md:73` "A release update leaves
    `/etc/recupdate.conf` alone, because it is not a base file"); `08-updating.ts:45` repeats the
    `:98` warning for EmberOS.
- Impact: privacy disclosures are the one place precision is the product. The page simultaneously
  overstates a network fetch that never happens (masking the real story, which is EMBER-DOCS-2:
  no revocation is possible), attributes Firefox/avahi behaviour to a headless server that has
  neither, denies automatic connections in plain words, and gives two opposite answers on whether
  disabling the daily check survives an update.
- Recommended fix: condition the revoked-list sentence on carrying a root key ("systems whose
  base carries a root key…; 1.2 carries none, so nothing is fetched and no list can apply");
  hide the desktop entries on the EmberOS flavour (or label the whole section per-OS); delete or
  scope the "Nothing goes online until you act" sentence; pick the `:100` persistence wording
  everywhere and remove the generic warning for `recupdate.conf` specifically.

## EMBER-DOCS-6 — Channel-help URL sends EmberOS users to the LevitateOS verification page

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recupdate/src/trust.rs:30` `CHANNEL_HELP_URL = "https://levitateos.org/security/channel"`,
    used in refusal messages (`:555`, `tools/recupdate/src/notify.rs:61`). `SECURITY.md:54`
    repeats the root URL.
  - That URL is the LevitateOS flavour page (`docs/website/src/pages/security/channel.astro`
    renders `ChannelPage distro="levitate"`; Ember's is at `/ember/security/channel/`). The page's
    hand-check commands are templated by flavour: `ChannelPage.astro:23` builds
    `channels/${osId}/stable.json` from the page's distro — the root page therefore tells an
    EmberOS user to fetch and compare `channels/levitateos/stable.json`, the wrong OS channel.
  - Stale revocation text on the same page: `:73` "Systems on 1.1 carry no key that could sign
    such a list" (EmberOS 1.2 is equally root-key-less; `SECURITY.md:49` says 1.1 **and 1.2**);
    `:88` states the revoked list exists in present tense ("signed by a root key") although no
    root key or list is published (`distro/keys/release/` has no `*.root.pub`/`revoked.json`);
    the `--skip-revocation-check` section (`:100-103`) describes an override that is a no-op on a
    base with no root key (`trust.rs:375-381` sets `checked=true` before any fetch).
- Impact: this is the page a user lands on when told their update channel may be stale,
  unverifiable, or signed by a withdrawn key — precisely the moment correct verification steps
  matter. For EmberOS it verifies the wrong channel file and describes a revocation system that
  cannot operate on their release.
- Recommended fix: make the help URL flavour-aware (e.g. derive from the installed os-release ID
  at message-build time, or point all flavours at a page that parametrises by OS), update the
  "Systems on 1.1" sentence to include 1.2, and mark the revocation/override sections as
  applying only to bases carrying a root key.

## EMBER-DOCS-7 — Disk encryption and unprotected boot files are undisclosed for EmberOS

- Severity: Medium
- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - Encryption exists and is preselected in the installer helper: `tools/tui/apps/install/disk-plan/src/machine.ts:79`
    defaults `encrypt: true`; the gate `encrypted` cells (A/B and mutable) passed for EmberOS in
    the release-level report. LevitateOS 1.2 notes say "disk encryption is preselected" in the
    install steps (`levitateos-1.2.json` install list) and carry the `boot-files-unencrypted`
    limit (`limits.json:387-397`, OSes `levitateos`/`acornos` only). EmberOS 1.2 notes omit both
    the preselection sentence (`emberos-1.2.json:36`) and any encryption/boot-files limit
    (`:47-57`).
  - The scenario itself records the caveat: `testing/install-tests/src/scenarios/encrypted.rs:8`
    "every partition but the ESP is LUKS2" — the EFI partition holding the (unsigned, Secure Boot
    off) boot loader/kernel/initramfs stays in the clear. That is exactly the
    `boot-files-unencrypted` text at `limits.json:392`.
  - Installation docs never mention encryption for any distro: `03-installation-disk.ts` shows a
    plain ext4/FAT layout and manual `mkfs` commands, and the shared command builder emits a
    plain apply (`docs/content/src/install.ts:234-235` `recpart apply --disk … --confirm DESTROY`,
    no `--encrypt`). No page mentions the recovery key, writing it down, or the ESP caveat
    (grep `encrypt|LUKS|passphrase` over `01-getting-started/*.ts` finds only a Wi-Fi passphrase).
- Impact: two failure modes. (1) A manual-path EmberOS installer follows the guide and gets a
  plain, unencrypted install without ever being told encryption was an option. (2) A helper-path
  installer gets LUKS2 preselected and reasonably believes the disk is protected, while whoever
  can write the ESP can replace the unsigned boot chain that unlocks it — on a release that
  already requires Secure Boot off. For a server product this physical-access caveat belongs in
  the limits, as it is for LevitateOS.
- Recommended fix: extend `boot-files-unencrypted` to `emberos` (or add an Ember limit with the
  same text) and add it to `emberos-1.2.json`; state in the install steps and
  `03-installation-disk.ts` that encryption is preselected in `disk-plan`, how the by-hand path
  requests it (`recpart apply --encrypt`), the recovery-key warning, and the ESP caveat.

## EMBER-DOCS-8 — "What was tested" does not contain the runs behind the headline claims

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - Prose claims tested security baseline, firewall closure, recmcp agent flow, backup and updates
    (`emberos-1.2.json:13-18,24`). The assertions for baseline/firewall/backup live in
    `testing/install-tests/test-scripts/test-installed-boot.sh` (audit `:58`, faillock/pwquality,
    sshd hardening/`sshd -T`, sig_enforce/kexec, Ember lockdown `:86-87`, public-zone 9090 closed
    `:94-95`, restic roundtrip, recmcp presence/version), and the agent flow in scenario
    `recmcp-one-root`. All passed in the release-level gate (34 cells) — the claims are true.
  - But `emberos-1.2.json` `tested[]` lists only 7 runs: busybox-reproducible, machine-state-update,
    mutable-update, other-root-guard, release-media, update×2. Neither `test-installed-boot`,
    `install`, `recmcp-one-root` nor `encrypted` appears. Cause: `xtask/src/tasks/release/mod.rs:603`
    `tested_from_runs` counts only runs whose `inputs` lead back to the release-product run id;
    those cells ran on test-install products, so they are silently dropped.
  - Rendering then misstates modes: `docs/website/src/lib/releases.ts:181` `testedSentence`
    names modes only on the first scenario. Alphabetically first is busybox-reproducible (A/B),
    so the sentence presents the set as A/B while `update` also ran mutable and
    `mutable-update` is mutable by name.
- Impact: a verifier (or the next auditor) cannot trace the headline claims to listed evidence;
  the published sentence under-reports mutable update coverage. This is an evidence-presentation
  defect, not a false claim — gate evidence exists and passes.
- Recommended fix: record test-installed-boot / recmcp-one-root / encrypted runs in `tested[]`
  (hand-checked rows via `--tested-from`, or fix the input chain), and make `testedSentence`
  name modes per scenario instead of only on the first.

## EMBER-DOCS-9 — "Open 9090 on a trusted network" firewall instructions do not bind anything to the trusted zone

- Severity: Medium
- Confidence: confirmed-by-code (absence verified by grep)
- Evidence: the only two instructions in the docs are
  `07-post-installation.ts:29` (`firewall-cmd --zone=trusted --add-port=9090/tcp --permanent`)
  and `05-emberos.ts:51` (`--zone=trusted --add-service=recweb --permanent`). Neither assigns an
  interface (`--add-interface`) or a source network (`--add-source`) to the `trusted` zone, so as
  written the rule sits in a zone nothing is bound to and the port stays closed on the public
  interface. `EmberHomePage.astro` console section ("open `recweb` in your browser") omits the
  closed-by-default port entirely (the correctly-closed default itself is verified correct below:
  `recipes/firewall.rhai:64-65`).
- Impact: an operator following the book opens nothing, concludes recweb is broken, and the
  natural next step — adding `recweb` to the public zone that their interface actually belongs
  to — exposes an administrative web console (Recipe/recab/terminal, TLS with a self-generated
  certificate per `tools/recweb/README.md:72-77`, itself undocumented in the EmberOS docs) to
  whatever network the public zone faces. Docs that produce insecure workarounds are a security
  defect.
- Recommended fix: give a complete, binding instruction (per-interface, e.g.
  `--zone=trusted --add-interface=<iface>` plus the service, or `--add-source=<trusted CIDR>`),
  recommend the SSH tunnel as the primary path, and mention the TLS certificate prompt. Add the
  closed-by-default note to the home-page console section.

## EMBER-DOCS-10 — Server-group lists and support-policy supply-chain claim omit `backup` (and its Fedora origin)

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - `docs/content/src/content/04-architecture/04-variants.ts:140` lists EmberOS groups as
    "(network, firewall, manuals, filesystems, web-console)" — no `backup`. The by-hand base page
    parenthetical (`04-installation-base.ts`, desktop-none branch) likewise names only network,
    firewall, manuals and filesystem tools. Correct lists exist elsewhere
    (`distro/variants/ember/distro.toml` `[desktop] recipes` includes `backup`;
    `05-emberos.ts:34` joins them dynamically).
  - `docs/support-policy.md:55`: "the server groups (network, firewall, manuals, filesystems)
    come from BaseOS/AppStream, and web-console (recweb) from the LevitateOS prebuilt" — omits
    `backup`, whose glibc source is **Fedora's** restic RPM, not Rocky:
    `recipes/backup.rhai:78` (`dl.fedoraproject.org/…/restic-0.19.1-1.fc45.x86_64.rpm`), by design
    (recipe header `:14-30` explains why Fedora's frozen tree is used on EmberOS too).
- Impact: minor for operators (receipts still list the truth on the machine), but the support
  policy's "no desktop stack to go stale" argument is inaccurate for the one group most likely to
  be relied on in a disaster, and its frozen-tree (Fedora release tree) is exactly the kind of
  upstream that moves files (cf. the `dead-pin-workaround`/`late-update-remedy` limits for other
  OSes, not applicable here only because this pin is fetched at build time into the signed part).
- Recommended fix: add `backup` to the two lists and correct `support-policy.md:55` to name
  backup's Fedora RPM source and the mirror that keeps the pin buildable.

## EMBER-DOCS-11 — Troubleshooting Secure-Boot answer describes a signed-release path EmberOS 1.2 does not have

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `09-troubleshooting.ts` Secure Boot answer, paragraph 1 (`:139` region) correctly
  says current releases boot unsigned and Secure Boot must stay off; paragraphs 2–3 (`:143,147`)
  then instruct MokManager enrollment of `enroll-emberos-key.cer` "on a signed release" with no
  statement that no published EmberOS release is signed that way (limits `uefi-only`/
  `secure-boot-off`, `limits.json:40,349`; no `enroll-*.cer` staged in the release folder). The
  paragraph is conditional ("On a signed release…"), so it is not false, but on the EmberOS
  troubleshooting page it is the only Secure-Boot guidance beyond "turn it off".
- Impact: an EmberOS user whose firmware refuses the loader may hunt for a MokManager prompt and
  certificate that will never appear, delaying the actual fix (disable Secure Boot).
- Recommended fix: one sentence — "No published EmberOS release is signed this way yet; if your
  firmware refuses the loader, turn Secure Boot off" — in the per-distro rendering.

## EMBER-DOCS-12 — Backup docs never say no schedule is installed

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `10-backup.ts` teaches a manual daily rerun ("Back up again", `:88-92`) and
  `emberos-1.2.json:15` advertises "the setup, daily command and restore steps". The recipe
  explicitly ships nothing automatic: `recipes/backup.rhai:7-11` "the recipe carries no schedule,
  autostart file, timer or periodic script" (the `recbackup` wrapper does not exist yet). The
  docs page's Limits list (`10-backup.ts:154-166`) covers half-written databases and password
  loss, but not the absence of scheduling/alerting.
- Impact: an operator can reasonably finish the guide believing backups are handled daily; in
  fact a missed manual run is silent data-loss exposure, on the release whose backup group is a
  headline feature.
- Recommended fix: one Limits bullet: "Nothing runs this for you — no timer or service is
  installed; run it daily (e.g. from cron/systemd timer of your own) and check `restic snapshots`."

---

## Verified correct

Important checks that passed (evidence in the same checkout/artifact):

- **Firewall default is closed as claimed.** `recipes/firewall.rhai:64-65` writes a public zone
  with only `ssh`, `dhcpv6-client`, `mdns` (matches `emberos-1.2.json:16`); the web-console recipe
  installs only a service definition (`recipes/web-console.rhai`, `recweb.firewalld.xml` port
  9090). VM test asserts it: `test-installed-boot.sh:94-95` (public allows ssh, leaves 9090
  closed); gate cell passed.
- **Security baseline files are really in the artifact.** Release rootfs
  `etc/pam.d/system-auth` carries `pam_faillock.so … deny=5 unlock_time=900` (×3) and
  `pam_pwquality.so` (builder: `rpm-effects.rhai:137-149`); `etc/ssh/sshd_config.d/10-hardening.conf`
  present (mode 0600, `rpm-effects.rhai:163-173`: `PermitRootLogin prohibit-password`,
  `PasswordAuthentication yes`, `MaxAuthTries 4`, `ClientAliveInterval 300`, …);
  `etc/audit/rules.d/10-base.rules` generated from `audit-rules.rhai` baseline (identity/scope
  watches, module-load and root-exec rules); module-sig enforcement + kexec disable in the
  installed init (`tools/recinit/templates/init_installed.template:265-275`).
- **Fresh-install boot options are really added.** `recsetup/plan.rs:924-941` appends `audit=1`
  always and `lockdown=integrity` for headless (`Desktop::None`), unless caller overrides;
  `test-installed-boot.sh:58,86-87` asserts cmdline + `[integrity]`; gate passed. (The gap is
  only the post-update inheritance — EMBER-DOCS-4.)
- **Update claims are true.** Gate update runs (A/B `A2cymLsfBJ4xx8sq`, mutable
  `A2d3EW7QJ2tUIafu`) evidence strings record emberos-1 (1.0, with the documented
  empty-GSettings-schemas harness workaround) and emberos-2 (1.1) both updating to serial 3 in
  both modes, changes kept, damaged-base and lower-serial refusals exercised — matching
  `emberos-1.2.json:18` and the `ember-1.0-installer` limit (`limits.json:507-520`).
- **No-root-key / no-MAC / hardware disclosures match the artifact.** `release.json` keys =
  only `2026-11`; `distro/keys/release/` contains no `*.root.pub`; built kernel
  `.artifacts/kernel/ember/6.18.70-ember/build/.config` has `CONFIG_SECURITY_SELINUX=y` and
  `CONFIG_SECURITY_LANDLOCK=y`, while the rootfs ships no SELinux policy (`etc/selinux/` holds
  only `semanage.conf`) — `no-mac` text (`limits.json:493-506`) is accurate. Hardware:
  `verification.hardware.records="missing"` with machines `intel-server`/`amd-server` in the
  signed manifest backs `hardware-unverified` (`limits.json:431-447`) and `vm-only`.
- **Shipped base/kernel claims match.** `distro/variants/ember/distro.toml` locks Rocky 10.3;
  rootfs `etc/chrony.conf` pool is `2.rocky.pool.ntp.org` (privacy page's Ember entry is correct);
  kernel is `6.18.70-ember` with `CONFIG_DRM_I915/AMDGPU/NOUVEAU` unset and ZSTD modules
  (`distro/variants/ember/kconfig`, built `.config`), matching `emberos-1.2.json:14`.
- **Daily check exists as described (mechanism).** `tools/recupdate/dist/recupdate-notice.timer`
  `OnCalendar=daily` + `RandomizedDelaySec=1h`, enabled in the rootfs (`timers.target.wants`);
  fetches `channels/<os>/stable.json` from `raw.githubusercontent.com` with
  `User-Agent: recupdate` (`net.rs:20`, `release.rs:250`); `check = off` in
  `/etc/recupdate.conf` stops `notice` before any network access (`check.rs:358ff`, README) and
  survives updates (EMBER-DOCS-5 is about the page's wording, not the mechanism).
- **Backup group and roundtrip are real.** `backup` is in EmberOS's default recipes
  (`distro.toml`), restic init/backup/restore roundtrip is asserted in
  `test-installed-boot.sh` (EmberOS section) and the gate cell passed; the backup guide's
  scope limits (home only, same-disk caveat, password loss) are stated at `10-backup.ts:21,79`.
- **Links/slugs otherwise resolve.** All `/docs/<slug>` links extracted from
  `docs/content/src` exist in the docs nav (cross-checked against `docs/website/src/lib/docs.ts`
  localisation, which prefixes flavours correctly); privacy anchors `#connections` and
  `#release-check-off` exist as ids in `PrivacyPage.astro`; `public/.well-known/security.txt`
  parses and expires 2027-12-01. The one semantic break is EMBER-DOCS-6.
- **`check-truth` guardrails exist** (`docs/website/scripts/check-truth.ts`): published notes
  must have non-empty `tested`, `tested_source`, `shipped`, and resolvable limit ids — the
  structural failures above (missing plain-key limit, stale `UPDATE_STATUS`) are content gaps
  this checker does not cover, not format errors.

## Checked with no material finding

- Hardware requirements (4 GB RAM headless / 32 GB disk, x86-64, UEFI, storage controllers
  built-in): matches `docs/content/src/pages.ts` HARDWARE/AB_LAYOUT and `_shared/kconfig`
  (`CONFIG_BLK_DEV_NVME/SATA_AHCI/VIRTIO_BLK/USB_STORAGE/MMC` = y). zram swap is configured
  (`installed-system.rhai` zram_swap), so the absence of a `no-swap` limit for EmberOS is correct.
- `emberos-1.2.json` `security: []` — no CVE-fix list is claimed; the baseline is (correctly)
  described under "new", not as security fixes. The page meta description mentioning "security
  fixes" is boilerplate (`ReleaseNotesPage.astro:59`), cosmetic only.
- Support-end mechanics: `SUPPORT_END=2027-07-01` is present in the artifact rootfs
  `etc/os-release` and declared in `distro.toml`, matching `docs/support-policy.md:56` and
  `SECURITY.md:5`. (The policy's conditional phrasing — move to 10.4 "if 10.3 is no longer
  receiving fixes" vs. the §"support period" definition of support end as a promise date — is
  muddled but not contradicted by code; noted here only.)
