# Meta-review lens — the DeepSeek reviews and the Grand Adjudicator

Date: 2026-12-21. Reviewer: meta-review / pilot-adjudication lens (third of three
concurrent full-context lens reviewers).

Materials read: all 21 corpus parts (`corpus/part-01.md`…`part-21.md`, 9,339
lines: consolidated audit, DeepSeek review report, 20 raw audit reports, 20
DeepSeek reviews), `grand-adjudication.md`, `canonical-backlog.md`,
`LENS-CONTEXT.md`, `CONTEXT.md`, and the context files used below
(`limits.json`, `emberos-1.2.json`, `gate.toml`, `gate-release.json`,
`gate-published.json`, `test-installed-boot.sh`, `SECURITY.md`, `release.json`,
`stable.json`, `releases.json`, `support-policy.md`, `checklist.md`,
`distro.toml`, `release-runbook.md`, `product-handoff.md`). Spot checks were made
read-only in `/home/vince/Projects/lev-wt/final` (HEAD `c1d808bf`, clean tree)
and its release folder `A2cvRiaBjU95lOUI`. No private key content was read; key
files are cited by name and stat only.

Confidence words: **[code]** confirmed in source, **[artifact]** confirmed in
the release artifacts, **[corpus]** confirmed by the supplied documents only,
**[reviewer-live]** depended on live GitHub objects and was not re-checkable
offline, **[needs-runtime]**, **[judgment]** severity/priority call.

---

## 0. Bottom line

- The Grand Adjudicator's **technical anchors are excellent**: I re-verified all
  ten P0 findings and the five headline refutations at source/artifact level and
  found no factual error in them. Its **meta-level bookkeeping is not**: it
  repeats several review claims that the final consolidated audit already
  corrected, misattributes two corrections to the reviews that made them,
  leaves one raw Medium (`RELEASE-TRUST-5`) with no canonical ID anywhere, and
  its own two deliverables disagree on what is release-blocking.
- The DeepSeek review's **five headline refutations are sound** (AB-2, KERN-9,
  MCP-2 verified in code; AUTH-2 verified against the shipped PAM stack plus
  the reviewers' disassembly; AUTH-10 sound by mechanism but still
  [needs-runtime]). Its **aggregate counts do not reconcile**: the report says
  28 primary duplicates while its own per-area table sums to 32, and
  161+27+5+32 = 225 > 221, whereas 161+27+5+28 = 221 exactly. Several area
  reviews also self-report duplicates that the table records as 0.
- The Grand Adjudicator's **P0 list matches its own ledger's ten High rows**
  exactly, and all ten hold. But its §9 "release-blocking by my judgment" list
  includes eleven items the backlog files as P1 and omits B-07, which is P0.
  The two documents must be reconciled.
- Net: the pilot adjudication is trustworthy for *what is true*, needs
  correction for *what was said about whom*, and has a few unqueued items.

---

## 1. Anchors verified: top canonical findings

Every P0 row was checked against the repository or the release artifacts. "Holds"
means the anchor below was reproduced; it does not re-prove impact at runtime.

| P0 | Anchor I checked | Result | Confidence |
|---|---|---|---|
| T-01 | `git ls-files distro/keys/release/` = `2026-11.pub` + `README.md`; `release.json` `keys` has one release key; `base.tar.zst` carries only `usr/share/levitate/release-keys/2026-11.pub`; `trust.rs:376-381` sets `checked=true` with no root key; `check.rs:183-184` copies it and `check.rs:304-309` warns only for `unchecked`; `SECURITY.md:31` admits the plain file; no plain-key limit exists in `limits.json` | Holds | [code][artifact] |
| B-01 | `recab/src/entry.rs:189-228` writes `linux /<dir>/vmlinuz` + `initrd`; `machine.ts:29,79` `encrypt: true`; `limits.json:387-397` `boot-file-unencrypted` OS list = levitateos/acornos only | Holds | [code][artifact] |
| B-07 | `.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.pem` = `-rw------- vince 5122`; `rg signing_key xtask/src/tasks/kernels/publish.rs` = no hits (no deletion/refusal) | Holds | [artifact][code] |
| M-02 | `recweb.service:18-26` explicitly rules out NNP/Protect*/Private*/Restrict*; `recweb.socket:6` `ListenStream=9090`; `web-console` has `deps=[]` (reviews) | Holds | [code] |
| M-04 | `grant.rs:640-669` writes `{name} ALL=(root) NOPASSWD: NOSETENV: … root-helper`; `helper.rs:15-20,492-503` ignores `by`/`confirmed_by`; `system_route.rs:2396-2397` refuses `--approve` with `--system` | Holds | [code] |
| U-01 | `recupdate/src/boot.rs:455-484` writes `loader.conf` and `LoaderEntryDefault` before first boot; `apply.rs:341-352` decides up-to-date by serial only; `apply.rs:421-444` clears the intent and reports done pre-reboot | Holds | [code] |
| U-02 | `gate.toml:84-86` has only the mutable `jq` cut (`interrupted-change`); `update-bridge` is not a cell; `notify.rs` contains no `interrupted` handling (so no automatic notice); Ember is headless | Holds; recovery outcome [needs-runtime] | [code] |
| P-01 | `sources.rs:459-473` parses `index.json` unsigned; `:706-726` refresh checks only the source name; `runtime.rs:19` official source is `LevitateOS/recipes@master` | Holds | [code] |
| P-02 | `helpers/acquire/net.rs:1-12` "any address on a granted port … no byte cap"; `inputs/config.rs:18-24` per-address endpoints/caps "Not rendered" | Holds | [code] |
| Q-01 | Built `.config`: `SCSI_HPSA/AACRAID/ARCMSR/PM8001/MVUMI/STEX/FC_ATTRS`, `ISCSI_TCP`, `NVME_TCP/FC`, `DM_MULTIPATH`, `TARGET_CORE`, `INFINIBAND` all unset; only `megaraid_sas`/`mpt3sas`/`smartpqi`/virtio in the shipped SCSI set | Holds | [artifact] |

Adjacent canonical rows I also re-anchored: Q-04 and Q-20 (I parsed
`initramfs-installed.img` myself: 1,064 inner entries, exactly 9 `.ko`, **zero**
`firmware` entries, no mdadm/lvm/dm-raid binaries); Q-19 (`NFP/QLCNIC/NETXEN_NIC/QED/SFC`
all unset); Q-07 (`EDAC_SKX/I10NM` unset, `ACPI_APEI_MEMORY_FAILURE` unset);
B-02 (`MODULE_SIG_FORCE` unset, `LOCK_DOWN_KERNEL_FORCE_NONE=y`); B-03
(`fail()` → `exec busybox sh`); B-04 (`release.rs:60-76` emits
`console=ttyS0 console=tty0` and says tty0 is `/dev/console`; init binds
`/dev/console`); B-10 (`recab passphrase` re-keys slots 0/1 with slot 2 as the
authorizing key; never rotates slot 2); F-01 (polkitd absent; only
`/usr/share/polkit-1/actions/*.policy` present).

Release facts verified: release gate = **34 Ember cells, 33 pass + 1 cached
`channel-trust`**, steps `host checks` and `desktop-apps stories` skipped
(`gate-release.json`); cached run `A2clcSY3pSEEV673` finished
`2026-12-21T07:26:31Z`, gate started `09:25:54Z`; published gate = 2 passing
`cold-fetch` cells at commit `6a57d389`. Local `release.json` SHA-256 =
`4fb7720c…` while the gate report records `de343a44…`; base/boot/ISO hashes in
the manifest match the gate report. The superproject `emberos-3` tag is an
annotated, unsigned tag on `c0f734b9`. `packages.base.files` in the shipped
receipt is a **21,621-row list**, which is why `write_base_manifest`
(`update_release.rs:655-680`, `as_object()`) silently no-ops.

## 2. The five headline refutations

| Raw | Review verdict | My check | Confidence |
|---|---|---|---|
| AB-2 (crash leaves default with `rd.emergency=reboot`) | Refuted | `recab/src/boot.rs:400-433` strips the trial option from the booted trial root *first*, then changes the default, then trials the other root. The pre-state has the trial root non-default and the default plain, so no window puts the trial option on the default. The GA's acceptance is correct. | [code] |
| AUTH-2 (faillock threshold mismatch / 3-try lockout) | Refuted | Shipped `system-auth` lines 7/10/11 carry `deny=5 unlock_time=900`; line 14 is the bare account line; `rpm-effects.rhai:130-150` generates exactly that. The account-phase-is-reset-only behaviour rests on review 07/11 disassembly, which I could not repeat. | [artifact]; exact binary [needs-runtime] |
| AUTH-10 (locked root defeats key SSH) | Refuted | `50-redhat.conf` ships `UsePAM yes`; the OpenSSH locked-account check is skipped with PAM. Mechanism sound; no test covers it. | [code]; [needs-runtime] |
| KERN-9 (no kernel freshness gate) | Refuted | `latest.rs:171-215` `kernel_problems()` queries kernel.org; `fresh.rs:16-24` `require_current()`; called at `build.rs:17,20,39` and `gate.rs:1332`. | [code] |
| MCP-2 (approval digests dropped) | Refuted as stated | `helper.rs:504-511` uses `approvals: Vec::new()`, but `system_route.rs:2396-2397` refuses `--approve` with `--system`; user installs that carry approvals do not go through the helper. Narrow system-recipe TOCTOU remains. | [code] |

The GA's "backlog refuted table" records AUTH-10 as plain refuted while §3 of
the GA says [needs-runtime] for the exact binary. Keep the needs-runtime
qualifier in the backlog too (see §3.3).

## 3. The DeepSeek review: scorecard

**What the reviews got right** (checked by me or by the GA and confirmed):
AB-2, KERN-9, MCP-2 (as stated), TRUST-8 (Recipe re-hashes cache bytes:
`download.rs:236-292` tee-hashes the cache copy against the pin and falls back),
CRYPTO-9's workflow subclaim (`docs/release-keys.md:222-224` claims a deployed
weekly workflow; the reviews say none is deployed), CRYPTO-7's normal
`/run/recpart` path, UPD-2's notification correction (`notify.rs` has no
`interrupted`), BACKUP-4's password-prompt correction, DOCS-5's
`check = off` reading (the privacy page distinguishes 1.0 commands from
`/etc/recupdate.conf`), DOCS-1's home-page qualification
(`EmberHomePage.astro:33` appends ", tested in virtual machines so far" while
`DownloadPage.astro:103` and `lib/variants.ts:73` do not qualify), NET-3's
stock-1.1 recipe-history correction, NET-4/AUTH-6 duplication, and HW-1's
PERC correction (H700-H730 are `megaraid_sas`, built in).

**Review-level errors confirmed**

1. **Aggregate counts are internally inconsistent (missed by the GA).**
   The review report says "161 confirmed, 27 overstated, 5 wrong/refuted, 28
   primary duplicates, 0 unverifiable" (part-02 lines 203-209). Its per-area
   table's duplicate column sums to **32**: 4+2+1+3+3+2+2+0+0+2+0+2+0+2+3+2+1+0+3+0.
   Then 161+27+5+32 = **225**, not 221; 161+27+5+28 = 221 exactly. So the
   summary's 28 is the only number consistent with one primary verdict per
   finding, and the table must be counting secondary duplicates (or be wrong) —
   the report never says which. Several reviews self-report duplicates the
   table records as 0: area 08 "5 clusters covering 7 duplicate entries",
   area 10 "5 duplicate root causes", area 11 "4 as secondary classification",
   area 18 "10 of 11 duplicate/cross-area overlap", area 20 "10/10
   non-independent". [corpus]
2. **Review 08 repeats a stale claim about the consolidated audit**: it says
   the consolidated report repeats "zero world-writable" at its verified-correct
   line; the consolidated text says "only the standard sticky world-writable
   `/tmp` and `/var/tmp`" (part-01 line 467). The literal "zero" error is in the
   raw MAC report. The GA caught this correctly. [corpus]
3. **Review 20's CHAIN-6 is inconsistent with review 02**: CHAIN-6 is marked
   confirmed while its text repeats the AB-2 crash-window step. The GA caught
   this correctly; the chain stands without the step. [corpus]
4. **Review 07's "no `pam_*` dynamic imports" in `chpasswd`** is imprecise: the
   binary links `libpam`, but its dynamic symbol table has no `pam_*`
   functions, so it does not call PAM. The GA's nuance is right and the
   conclusion (no PAM quality at install; yescrypt initial hashes) stands.
5. **Review 16's DOCS-5** correctly narrows three of four subclaims; only the
   revocation-fetch sentence is cleanly false, and it is false for every 1.2
   system, not only EmberOS. [corpus]

**Where I disagree with the GA's criticism of a review**

- **GA §3 item 3 is misattributed.** It says "Review 11's faillock citation
  says `system-auth:14` carries `deny=5 unlock_time=900`; line 14 is the bare
  account line". Review 11 says the opposite: "line 14 `account required
  pam_faillock.so` has no options" and "Correct citation: line 14 carries no
  deny/unlock_time options". The error is in the *raw WEB-1* citation, which
  review 11 corrected. [corpus; artifact confirms line 14 is bare]
- **GA §3 item 2 is at best imprecise.** It says "Review 20's CHAIN-4 wording
  repeats uniform `deny=5/900` and 'permanent admin lockout' while review 07/10
  had already narrowed these". Review 20's CHAIN-4 row explicitly corrects
  both: "(1) 'permanent admin lockout' → repeatable lockout … (2)
  `deny=5 unlock_time=900` is not the whole shipped behavior …". The claims
  appear in the quoted raw column, not in review 20's verdict. [corpus]

## 4. The Grand Adjudicator

### 4.1 Correct calls

- The five refutations are adjudicated correctly (§2 above).
- The version-1 review verdicts that were accepted are right: TRUST-8
  (resilience only), CRYPTO-9 (merge with TRUST-3), CRYPTO-7 (mechanism
  corrected), RELEASE-1 High→Medium, RELEASE-4 Low, RELEASE-6 (scope to the ISO
  container), RELEASE-12 (receipt exists; schema mismatch), GATE-1/2
  High→Medium, GATE-6 Low, AUDIT-1 Medium, BACKUP-1 Medium, DOCS-1 Medium,
  MAC-1 Medium, INSTALL-2 impact correction, INSTALL-1 mechanism correction,
  ROOTFS-4 sysext-socket correction, NET-3 stock-1.1 correction.
- The 34-cell gate facts, the `release.json` hash mismatch, the tag facts
  (reviewer-live), the hardware hollow-record gate, and the `release-set.json`
  detail in A-11 are all right.
- The GA is right to keep T-01 as P0 #1 on its own judgment, even after
  downgrading the raw Critical to High: every other fix is delivered through
  that key.

### 4.2 Errors and overstatements

1. **Stale contradiction-matrix rows (5 of 30).** The consolidated audit in the
   corpus already carries the corrections, but the matrix still lists them as
   open:
   - #1 "all 94 Medium findings": the corpus says 92 in both places I can find
     (part-01 lines 18-19 and 422).
   - #2 AB-2: consolidated §11 already says the raw claim "was refuted by the
     DeepSeek review" (part-01 lines 374-376).
   - #5 KERN-9: the consolidated Medium themes no longer list kernel freshness,
     and its verified-correct section says KERN-9 was refuted (part-01 lines
     477-480).
   - #10 Ember home page: consolidated §9 lists `DownloadPage.astro:103` and
     `variants.ts:73`, not the home page (part-01 lines 322-325).
   - #26 "no C-sudo NOPASSWD wheel rule": consolidated verified-correct already
     says "no *general* NOPASSWD wheel rule (only the command-scoped
     recipe-ginux-guard rule)" (part-01 lines 469-473).
   These should be marked "already applied" or dropped. [corpus][code]
2. **AUDIT-6 appendix claim is stale.** GA §3 item 6 says all-findings.json and
   the appendix still carry the malformed title. The consolidated appendix row
   is correct in the corpus (`| EMBER-AUDIT-6 | Medium | Gate coverage proves
   audit *files exist*, not that anything is recorded |`, part-02 line 1); the
   malformed heading is in the raw report (`09-audit-subsystem.md:41`) and
   reportedly in `all-findings.json` (outside the corpus). Name the file
   precisely. [corpus]
3. **One raw Medium has no canonical ID anywhere: `RELEASE-TRUST-5`**
   (test/env overrides live in root update paths; review 01 says "overstated as
   Medium" and notes `RECUPDATE_CHANNEL_URL`/`RECUPDATE_SKIP_REVOCATION_CHECK`
   are documented production-recovery paths). It is absent from the GA, the
   backlog, and the Low themes. [corpus][code: overrides confirmed at trust.rs:49-86]
4. **Two raw Mediums are missing from the GA ledger.** `BACKUP-3` (docs backup
   includes `~/Restored`) survives only as backlog W-03, and `RELEASE-TRUST-5`
   as above. Nine Low/Info IDs are also unnamed in the GA: TRUST-7, MAC-9,
   AUDIT-7, AUDIT-10, MCP-3, WEB-3, DOC-1, MCP-6, RECIPE-10. The theme intro
   says "the themes below name them" for all 101 Low/Info IDs; that is not true
   as written. [corpus]
5. **Ten findings the GA itself adjudicated have no backlog row**: P-05, P-07,
   U-05, A-19, DOCS-5, INSTALL-1, RELEASE-4, AUDIT-9, MCP-4, MAC-8
   (grep with token boundaries; e.g. P-05 and U-05 are Medium rows in the
   ledger but appear nowhere in the backlog). Some may be deliberately folded,
   but nothing says so. [corpus]
6. **The top P0's acceptance omits the offline plaintext key backup.**
   `docs/release-readiness.md:16` records that the owner backed up
   `~/.config/levitate/release.key` offline before 2026-12-07, i.e. before any
   encryption existed. Encrypting the working copy and shredding it does not
   remove that copy. Review 18 found this; the GA's T-01 acceptance and §9 do
   not mention destroying/recreating the offline copies. [corpus][judgment]
7. **The backlog references canonical IDs that do not exist**: "G-05
   (power-loss/ENOSPC cells), G-08 (backup/web tests), G-09 (hardware waiver)
   and D-06 (audit gate)". The GA defines no G-05, G-08, G-09 or D-06 (it has
   G-01…G-03, G-07, G-10, G-13, G-14 and D-01…D-05). Either define them or
   rewrite the note with real IDs. [corpus]
8. **Tier drift between the two deliverables**: T-16 is "Medium→Low" in the GA
   ledger but "L/M" in the backlog; T-23 is Low in the ledger but "L/M" in the
   backlog. Minor, but the backlog's severity column should match the ledger.

### 4.3 Severity calls I would revisit

- **Q-19 vs Q-01.** Missing server NIC families (`QED/QEDE/SFC/NFP/QLCNIC/NETXEN_NIC`)
  are rated Medium while missing storage controllers are High. Both make a
  class of servers unable to complete an install (a NIC-less install can still
  proceed with `--parts-from`, which is the only rationale I can see, and the
  GA does not state it). Either rate Q-19 High or write the distinction down.
  [judgment][artifact]
- **M-01 (no MAC / no sandboxing) Medium vs Q-01 High.** Defensible because
  `no-mac` is disclosed; but the `no-mac` text also claims a "systemd limits"
  floor that the artifact contradicts for sshd/auditd/own units. The GA notes
  this and still rates Medium; keep it, but the disclosure fix should not wait
  for the SELinux design. [judgment]
- **T-01 Critical→High.** Defensible (a custody exposure is not a demonstrated
  compromise), and the GA keeps it P0 #1. Record the downgrade rationale in
  DEC-1 so a reader of the release decision sees it. [judgment]

## 5. P0/P1 ordering

The backlog's P0 is exactly the GA ledger's ten High rows, in a defensible
order: trust root → boot/LUKS → module key → network console → agent grant →
mutable trial/power-loss → Recipe index/egress → storage. All ten verified.

The **problem is that the GA's §9 disagrees with it**. §9 calls twelve groups
"release-blocking by my judgment": T-01, B-01, T-02/T-23, A-07, U-01/U-02,
M-02, M-04, P-01/P-02, W-01/W-02, G-01/G-02, Q-01/Q-19/Q-20, D-01/D-04.
Against the backlog:

- In §9 but P1 in the backlog: T-02, T-23, A-07, W-01, W-02, G-01, G-02,
  Q-19, Q-20, D-01, D-04 (11 rows).
- P0 in the backlog but absent from §9: B-07.
- The backlog also does not carry T-23's dependency: if `2026-11.pub` is
  retired at cut-off, `trust_path.rs:102-114` fails before `--break-trust-of`
  can help (verified in source). That makes T-23 a real operational blocker for
  the trust-root work, which argues for promoting it near T-01/T-02.

Recommended resolution (one of):
- **A (preferred):** keep the backlog's ten P0 rows as the release-blocking set,
  promote **T-02** (it is the honesty of T-01's `check` output and is cheap),
  keep T-23 at the top of P1, add **B-07** to §9, and retitle §9 to "recommended
  fix order, including P1 quick wins".
- **B:** if §9 is authoritative, the backlog's P0 must grow to match it, which
  makes "P0" ~20 rows and loses its meaning.

Either way the two documents should agree on the word "release-blocking".

## 6. Contradiction table (my findings)

| # | Source A | Source B | Resolution |
|---|---|---|---|
| 1 | GA §3: review 11 says line 14 carries `deny=5/900` | Review 11 text: line 14 has no options; raw WEB-1 was wrong | B; correct the GA attribution |
| 2 | GA §3: review 20 repeats permanent lockout / uniform 5-900 | Review 20 CHAIN-4 row corrects both | B; correct the GA attribution |
| 3 | GA contradiction #1: 94 Medium | Consolidated method + Medium intro: 92 | B; row already resolved |
| 4 | GA contradiction #5: remove KERN-9 from Medium themes | Consolidated themes omit it; verified-correct says refuted | B; row already resolved |
| 5 | GA contradiction #10: home page unqualified | `EmberHomePage.astro:33` qualifies it; consolidated §9 names download/compare | B; row already resolved |
| 6 | GA contradiction #26: no C-sudo NOPASSWD wheel rule | Consolidated verified-correct says "no general … only the command-scoped rule" | B; row already resolved |
| 7 | Review report: 28 primary duplicates | Its table sums to 32; area reviews report 5/5/4/10/10 clusters | A is forced by the 221 partition; table must include secondary tags or be wrong |
| 8 | GA §9: twelve release-blocking groups | Backlog P0: ten rows, different set | Reconcile; see §5 |
| 9 | GA ledger T-16 Low | Backlog T-16 L/M | Align |
| 10 | Backlog note: G-05/G-08/G-09/D-06 | GA defines none of them | Rewrite the note |
| 11 | GA: Low themes name all 101 | 9 Low/Info IDs unnamed | Add IDs or soften the claim |
| 12 | GA: 92 Mediums presented | TRUST-5 and BACKUP-3 absent | Add canonical IDs |
| 13 | GA: Q-01 High | GA: Q-19 Medium, same install-blocking class | Explain or align |

## 7. What I could not verify

- **Reviewer-live facts**: releases-repo tag contents, GitHub asset timeline and
  digests, `channels/revoked.json` 404, absence of the expiry workflow, the
  sources-check run failure. I verified the local counterparts (hashes,
  `release.json`, `stable.json`, workflow file text) but not the live objects.
- **Runtime**: AUTH-2's exact `pam_faillock.so` account-phase behaviour,
  AUTH-10's exact OpenSSH binary, U-02's power-cut recovery, NET-3's stock-1.1
  persistence, hardware behaviour.
- **Hardware**: every Q-* driver/platform row is a config/artifact fact; whether
  a given controller/NIC/BMC works is untested and disclosed.

## 8. Traceability appendix

Raw IDs present in the corpus appendix but absent from the GA (11, excluding
CHAIN-8/9 which appear as "CHAIN-7/8/9/10"):
`RELEASE-TRUST-5` (Medium), `BACKUP-3` (Medium), `RELEASE-TRUST-7`, `MAC-9`,
`AUDIT-7`, `AUDIT-10`, `MCP-3`, `WEB-3`, `DOC-1`, `MCP-6`, `RECIPE-10`.

GA canonical IDs with no row in the backlog (10):
`P-05`, `P-07`, `U-05`, `A-19`, `DOCS-5`, `INSTALL-1`, `RELEASE-4`, `AUDIT-9`,
`MCP-4`, `MAC-8`.

Review-found items in neither GA nor backlog (Low/Info unless noted):
`RECIPE-12` (backup/web-console not mirrored), a lost `disk.key` blocking the
supported passphrase change, no mode/owner check on the plain key file, the
8-char LUKS passphrase floor, the publish tag step not retry-safe, and
`SOURCES.txt` labelling Rocky SRPMs `[fedora-source-packages]`. The offline
plaintext key backup (§4.2 item 6) is the only one of these I would call
material.

## 9. Confidence

High confidence in the anchor verifications, the two misattributions, the
stale-matrix rows, the missing IDs/rows, the count inconsistency, and the
P0/§9 mismatch. Medium confidence in the severity re-rating suggestions and in
the exact reading of the review table's duplicate column. All source checks
were read-only; nothing here depends on a build, VM, or private key.
