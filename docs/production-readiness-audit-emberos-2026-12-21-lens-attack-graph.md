# Attack graph / red-team composition lens

Reviewer: attack-graph lens on the EmberOS 1.2 serial 3 audit.
Date: 2026-12-21. Read-only.

Corpus read: all 21 parts (`corpus/part-01.md`…`part-21.md`), all 22 context files,
`grand-adjudication.md`, `canonical-backlog.md`. I re-checked links in the repository at
`/home/vince/Projects/lev-wt/final` (HEAD `c1d808bf`) with read-only `sed`/`rg`; no build,
gate, VM, install or artifact mutation was run, and no key or token content was read.

Confidence words: **confirmed-by-code**, **confirmed-by-artifact**, **needs-runtime**,
**needs-hardware**, **speculative**. Canonical IDs (T-01, B-01, …) are the Grand
Adjudicator's; raw IDs are `EMBER-*`.

---

## 1. Independent checks I ran (chain anchors)

| Link | Check | Outcome |
|---|---|---|
| Installed entries are loose files | `tools/recab/src/entry.rs` `Entry::new` | Confirmed: writes `linux /<dir>/vmlinuz`, `initrd /<dir>/initramfs.img`, `root=PARTUUID`, no hash/UKI |
| No root key ⇒ revocation "checked" | `tools/recupdate/src/trust.rs` no-root branch; `check.rs` JSON copy | Confirmed: `checked = true` with a note, no list fetched |
| Agent grant is per-UID | `tools/recmcp/src/grant.rs:640-652`; `helper.rs:15-20,492-512` | Confirmed: sudo rule by account; `by`/`confirmed_by` "decide nothing"; `approvals: Vec::new()` |
| `--approve` refused for system changes | `tools/recipe/src/bin/recipe/system_route.rs:2394-2399` | Confirmed (the text, not just the review) |
| AB-2 refutation | `tools/recab/src/boot.rs:406-449` | Confirmed: `set_trial(booted,false)` runs first; no window leaves the default carrying `rd.emergency=reboot` |
| Mutable update has no trial boot | `tools/recupdate/src/boot.rs:368-442,459-484`; `apply.rs:341-352,421-444` | Confirmed: default set before first boot; "up to date" by serial only; done before reboot |
| Encryption preselected | `tools/tui/apps/install/disk-plan/src/machine.ts:29,79` | Confirmed: `encrypt: true` |
| Unsigned recipe index from `master` | `tools/recipe/src/sources.rs:459-473,711-723`; `runtime.rs:19` | Confirmed: parse only, source-name equality, `branch = "master"` |
| Ginux egress is port-only | `helpers/acquire/net.rs:1-12`; `inputs/config.rs:14-24` | Confirmed: "any address on a granted port", per-address endpoints/caps not rendered |
| Release-root refusal reads the kept index | `sources.rs:165-200,1195-1210`; `commands.rs:2195-2232` | Confirmed: `published_entry` from kept index, fresh index fetched later for install |
| recweb wildcard, unsandboxed | `tools/recweb/data/recweb.socket:6`; `recweb.service:9-30` | Confirmed: `ListenStream=9090`, explicit rejection of sandbox directives |
| Init fail-open and emergency shell | `init_installed.template` `fail()`, sig/kexec block, `repair_modes`, console bind | Confirmed: shell unless `FAIL_REBOOT`; one token skips sig+kexec; warnings only; repair chroot before `blockdev --setro`; I/O to `/dev/console` |
| Disk key not rotatable | `tools/recab/src/passphrase.rs:50-58,118-150`; `luks.rs` `DISK_KEY_REL`, `open_other` | Confirmed: passphrase command rewrites slot 0/1 only, disk key opens `/var` and the other root |
| Console ordering | `distro/builder/src/release.rs:60-76` | Confirmed: `console=ttyS0 console=tty0`, comment says tty0 is `/dev/console` |
| sshd installed, not enabled | `distro/builder/os-recipes/installed-system.rhai:90-98` | Confirmed: capability services only `chronyd`/`auditd` |

Everything else below rests on the raw reports and the DeepSeek reviews in the corpus, as
adjudicated by the Grand Adjudicator; I mark where I am relying on them rather than on my own check.

---

## 2. The Grand Adjudicator's chains, verified

The Grand Adjudicator's §7 rows `X-1…X-10` are the raw `CHAIN-1…CHAIN-10` in order. Verdicts
are mine; "clean" means no refuted finding and no false link survives in the row.

| Chain | GA row | My verdict | Refuted / false links | Prerequisite realism |
|---|---|---|---|---|
| X-1 Release-key → fleet root | T-01 → hostile release → no withdrawal, freeze, P-04 | **Stands, with a split** | none refuted | **High**: the key is a plain file in the same owner account that runs agents |
| X-2 Recipe → persistence past rollback | P-01 → P-06 → P-02 → P-03 → M-05 | **Stands; the "bounded" mitigation is gone** | none refuted; P-09 removes the release-root bound | **Medium**: needs catalog/index compromise or a source added (keeper shown after write) |
| X-3 Agent user → root | M-04 → helper ops → persistence; D-01 | **Stands with the GA's pruning** | raw CHAIN-3's MCP-2 digest link is refuted as stated (residual is M-10) | **High**: an active grant is normal operation |
| X-4 Network → admin | 9090/22 → phish/guess → su/sudo → root; or lockout | **Stands, but the lockout and brute-force framing need correction** | raw CHAIN-4's AUTH-2 3-try/600 s link is refuted; "pubkey SSH lockout" is refuted; "permanent lockout" is wrong | **Medium**: sshd is off by default and 9090 is closed; both need an operator action |
| X-5 ESP write → permanent decryption | B-01 → passphrase → disk.key (B-10) → decrypt forever | **Stands** | raw CHAIN-5's CRYPTO-7 "world-readable installer secrets" link is overstated; its B-06 isolation wording is overstated | **Medium/High**: physical access or any root/code-exec |
| X-6 Power loss / bad kernel → brick or silent downgrade | A-01/AB-1 → AB-6 → AB-9 → U-01 → U-02 → U-03 | **Stands only after deleting AB-2** | **AB-2 (reboot loop) is refuted** and is still in raw CHAIN-6 text | **Medium**: power event or hardware fault over a server's lifetime |
| X-7 Local → root | M-01/M-02 → K-01 → M-03 | **Stands with corrections** | raw CHAIN-7's `kernel.unprivileged_userns_clone` is not mainline; "guard passes caller-named paths" is unsupported | **Medium**: any local code execution |
| X-8 DoS / evidence destruction | D-04 flood → rotate → fill /var → SUSPEND → no watchdog/BMC | **Stands as two chains, not one** | **The rotate→fill link is false**: 8 MB × 5 rotation cannot fill `/var` | **High**: any local user or network noise |
| X-9 Backup failure → unrecoverable | W-01 → W-02 → W-04 → W-05 | **Stands** | none refuted | **High**: the operator follows the docs |
| X-10 Recovery deadlock | Q-09 → unseen prompt → Q-05 → B-11 → B-10 → W-05 | **Stands; needs-hardware for the platform half** | raw CHAIN-10's AUTH-10 "locked root defeats key SSH" is refuted; "no cryptenroll anywhere" is wrong (binary ships, no wiring) | **Medium**: power event, disk fault or lost passphrase |

### 2.1 Per-chain notes

**X-1.** The chain is real and is the dominating one (see §5). Two corrections:
1. `P-04` is not a link in the key-compromise chain. `recipe --system apply-release` requires
   root to run; it is a *second, local-root path* to an unsigned base
   (`cli.rs:425`; `release.rs:190-223`), not something a remote attacker needs after stealing the
   key. The GA's own raw CHAIN-1 text says this ("a second, independent root path needs no key"),
   but the X row lists P-04 among the steps. Split it out.
2. `T-02` (`revocations:"checked"`) does not enable the attack; it hides it from the agent/JSON
   consumer. Keep it as an amplifier, not a step.
   The freeze leg (T-03) is independent of key theft: an expired or replayed channel is accepted
   because freshness is warn-only (`trust.rs:521,573-663`), so a *dead* signer and a *thief*
   produce the same "up to date".

**X-2.** I agree with review 12 and the GA that `P-09` removes the claimed containment: the
release refusal decides "system group" from `ABOUT.kind`/`needs.outputs` in the kept index
(`sources.rs:172-196`), then `Purpose::Install` fetches a fresh index (`sources.rs:969-970`) and
runs that recipe. The X-2 row still lists "SHA-256 pins" among the breakers. Under the row's own
prerequisite (index compromise), the pin and the payload come from the same attacker-controlled
index, so the pin is not a breaker; it only bounds mirror/transport tampering. The real breakers
left are Ginux's ptrace host-file boundary and the release-carrying root's name-based refusal
(which P-09 shows is bypassable for system groups it does not carry).

**X-3.** Correctly pruned of MCP-2. State the prerequisites the GA states only in the M-04 row:
a *current grant* and, for `recipes.put`/`boot-other`/restart, the **change** level. A prepare-only
grant still allows `recipe.install place=everyone` and update/remove in the spare root. The
step "erase audit (D-01)" is a post-root amplifier, not needed for persistence; keep it in the
chain but do not count it as an independent link. `recmcp connect` auto-exec (MCP-6) is Info and
bounded by same-user privilege (review 11); it should not be drawn as a High edge.

**X-4.** The GA's contradiction #24 corrects "permanent admin lockout" to a repeatable
10–15-minute lockout, but the X row still says only "lock admin via faillock". Corrections:
- The AUTH-2 refutation stands (`pam_faillock` account phase ignores `check_tally` and resets;
  auth lines carry `deny=5 unlock_time=900`). The "3-try/600 s" mismatch must **not** be carried
  into the chain, contrary to review 20's suggestion.
- Pubkey SSH is not locked out (`UsePAM yes`; OpenSSH checks locked accounts only without PAM) —
  this is a breaker, not a step.
- "Guess password" conflicts with WEB-1's own finding that brute force is bounded (4 s uniform
  delay, per-source and per-account caps, faillock). The realistic edges are phishing of the
  self-signed console, MITM on first visit, a *weak* installer-set password (H-01 proves a
  5-char root password in the gate), or a recweb parser bug. Reword.
- The trusted-zone docs edge is real (`trusted.xml target="ACCEPT"`): following the docs either
  does nothing or opens every port.

**X-5.** Strongest confidentiality chain; every link I checked holds. Drop the CRYPTO-7 link
(raw CHAIN-5 quotes "installer secret files briefly world-readable"): `/run/recpart` is made 0700
before secrets are written in the normal path; the real residual is the ignored chmod error and
the `/run/recab` temp path (review 18). B-06 (`repair-modes` pre-lock chroot) is real but is a
separate amplifier: a tampered root's own init runs as root anyway; the distinct deltas are
pre-lock timing, unrestricted devices and the 30 s repeat (review 05). Add the practical path to
this chain from §4 (Y-3, Y-4).

**X-6.** **Must be written without AB-2.** `boot.rs:406-449` strips the trial option from the
booted root first; the old default was already plain. A crash leaves stale trial state that
`started`/`reconcile_trial` repairs. The chain that remains is real and is the one A/B exists for:
torn FAT writes (`target-root/src/lib.rs:498-540`), a corrupt `.previous` wedging refresh
(`recboot/src/firmware.rs:245-256`), ESP orphan temps, mutable's permanent default before first
boot, no power-cut cell for a real apply, and no space preflight. Preserve the raw split
**High (mutable) / Medium (A/B)** in the appendix; the GA's ledger does, its X row does not.
Also add the review-02 missed finding (half-written safe-graphics entry can be *promoted*, not
just reported) as a step; the GA's A-01 acceptance carries it but X-6 does not.

**X-7.** Corrections from review 21: `kernel.unprivileged_userns_clone` is a Debian/Ubuntu knob;
use `user.max_user_namespaces` (or `CONFIG_USER_NS` plus no sysctl). The sudoers rule pins
`--state-root`/`--run-root`; what passes through is `--work-overcommit` and bounded storage values,
not caller-named paths. Add the mitigating fact: wheel already has password sudo
(`%wheel ALL=(ALL:ALL) ALL`), so the increment is passwordless + shared uid 65534 + no caps, not
first-time root. This chain is an *enabler* of X-3/X-5, not a standalone High (the GA rates it
Medium via M-01/M-03/K-01, correct).

**X-8.** Split it. The audit flood erases evidence (40 MB rotate; confirmed); the SUSPEND path
needs a *separate* disk-fill source (update cache retention U-03, Recipe store/journal, backup
nesting, no per-user caps M-03/CHAIN-7). Rotation itself is bounded and cannot fill `/var`
(review 20 is right; the GA's X row still writes the false arrow). The "no watchdog/BMC" half is
a separate recovery chain (also in X-10). `-f 1` means kernel-side losses printk only, and
`--backlog_wait_time 60000` can stall audited syscalls during a flood (confirmed).

**X-9.** Clean. One framing note: the title says "backup compromise", but the steps are backup
*absence and misuse*; the attacker-writes-the-repo variant is not evidenced. Keep "most likely
outcome: never run" in the title/impact (raw BACKUP-1/CHAIN-9).

**X-10.** Clean after two corrections: "no cryptenroll/tang/clevis **wiring** in installer/initramfs"
(the `systemd-cryptenroll` binary ships), and drop AUTH-10. Important interaction: the "emergency
shell" breaker is itself weakened by B-04, because the shell binds to `/dev/console`, which the
console ordering makes `tty0` on headless serial. The GA notes this; the X row should show it as
a broken breaker, not a mitigation. `W-05` is also the wrong ID for "backup lacks /etc": home-only
scope is `BACKUP-6` (Low/Info in the ledger), while W-05 is "no backup scenario". Fix the link.

### 2.2 Chains as compositions, not findings

All ten are composites (review 20: 10/10 duplicate/non-independent; the GA says the same).
They must not be added to the High/Medium totals. The GA's ledger is consistent with this; the
raw appendix still counts six chain Highs among the 27, which is a counting error, not a new
fact.

---

## 3. Refuted-finding contamination register

Refuted or materially corrected items (GA §3, backlog "Refuted / closed-by-evidence") and
where they still appear in chain text:

| Refuted item | Still in | Required action |
|---|---|---|
| **AB-2** make-default crash leaves default with `rd.emergency=reboot` | raw CHAIN-6 (part-13); audit §11; review 20 repeats it while marking CHAIN-6 confirmed | Delete from CHAIN-6; keep stale-trial repair. The GA's X-6 is already clean |
| **AUTH-2** account-phase 3-try/600 s mismatch | raw CHAIN-4; review 20 suggests carrying it | Do not carry it: the account phase resets and does not deny; auth lines are 5/900 |
| **AUTH-10** locked root defeats key SSH | raw CHAIN-10 | Delete; `UsePAM yes` means the locked-account check is skipped |
| **MCP-2** approval digests dropped on the helper path | raw CHAIN-3 | Replace with M-10 (narrow one-root TOCTOU, not digest-bound because `--approve` is refused for `--system`) |
| **CRYPTO-7** recpart writes secrets world-readable | raw CHAIN-5 | Replace with the `/run/recab` temp + ignored-chmod residual |
| **CRYPTO-9** releases workflow alerts below 10 days | raw CHAIN-1/trust text? (the workflow claim is in area 18/01 text) | No chain should use a monitor as a breaker; none exists |
| **KERN-9** no kernel freshness gate | not in a chain | Keep out of any "blind update" chain |
| **TRUST-8** silent installer-cache tamper | not in a chain | Recipe re-hashes; resilience only |
| **BOOT-6** "defeats the isolation rollback depends on" | raw CHAIN-5, X-5 context | Reframe: pre-lock timing/devices/repeat, not a new boundary |
| **AUTH-3** "including pubkey SSH" | raw CHAIN-4 | Pubkey SSH is not locked out; it is a breaker |
| **A-04 / INSTALL-1**, **INSTALL-2**, **NET-3**, **NET-4**, **ROOTFS-4**, **AUDIT-9**, **HW-1**, **HW-14**, **HW-7** | chain text may quote the raw mechanism | Use the corrected mechanisms in any chain that cites them |

Result: **the GA's X rows do not rely on a formally refuted finding**, but three of them
(X-4's lockout framing, X-6's inherited AB-2 text in the corpus, X-8's false causal arrow) still
need the corrections above, and X-10's `W-05` attribution is wrong.

---

## 4. Missing cross-area chains

These are compositions of already-confirmed findings that neither the raw chains nor the GA's
X-1…X-10 draw. Severity is the composed impact, not a new finding.

**Y-1 Installer payload tampering → root install (High impact, Medium prerequisite).**
Write the USB payload partition (shared/flashed media, a resized ISO, or post-flash modification)
→ swap `filesystem.erofs`/kernel/initrd, whose hashes are checked nowhere and which the signed
manifest does not name (`guards.rs:273-282`; `release.json` key walk) → craft os-release with a
valid profile → `recsetup`/`recab` trust it and install as root (A-11). The pre-flash ISO SHA-512
is the only defence and does not cover this. Breakers: GPT/type checks, EROFS magic.
Residual High; needs-runtime for the exact install path. This is the install-time twin of X-1/X-2.

**Y-2 Time skew → channel freshness and TLS trust (Low/Medium).**
Rogue DHCP NTP or on-path NTP (`chronyd` always enabled, trusts `/run/chrony-dhcp`; NET-6) or a
wrong RTC → channel freshness compares against local now and is warn-only (T-03;
`trust.rs:573-663`) → an expired/replayed channel looks fresh, hiding a newer serial; also
poisons audit/TLS timestamps. Because freshness is warn-only anyway, time is an amplifier of the
freeze, not its cause. Confirmed-by-code.

**Y-3 Console/BMC → live medium root → boot-chain rewrite → X-5 (High confidentiality).**
Reach the console (physical or BMC SOL, which may be network-reachable) → boot the ISO (Secure
Boot off) → live medium is passwordless root on every console (MAC-9,
`install_ux.rs:23-27`) → mount the installed ESP → replace the initramfs/entry → the owner later
types the LUKS passphrase → X-5. This is the concrete path behind X-5's abstract "physical
access"; the live ISO should be treated as a root credential (MAC-9's own conclusion).

**Y-4 Boot failure → unauthenticated initramfs shell → ESP rewrite (Medium/High, console-
dependent).** Cause a default-entry failure (detached disk, corrupt entry, wrong passphrase ×6)
→ `fail()` execs `busybox sh` with no password and no timeout (B-03; default entries
deliberately carry no `rd.emergency=reboot`, `entry.rs:40-46`) → ESP/block devices are available
→ install a fake initramfs. On headless serial the shell goes to `/dev/console` = `tty0`
(B-04), so this is reachable only on a VGA console or after fixing console ordering; when
reachable it feeds X-5. Breakers: none; trial entries reboot instead.

**Y-5 Same-user process → release key + publish token → forged fleet release (High).**
Any process as the owner user reads the plain release key (T-01) and, during a publish, the
`GH_TOKEN` placed in every `gh`/`git` child environment (review 18's missed finding; xtask is
dumpable, no zeroization) → sign a `release.json`/`stable.json` with a higher serial → with the
token, write assets/tags and push the channel (the releases repo `main` has no branch
protection; RELEASE-8) → every system accepts. Without the token the attacker can still sign a
release and wait for an unwitting upload; with it the chain is complete. Breakers: the signer's
non-dumpability during signing only; serial checks are in the tool, not the server. This is the
strongest X-1 variant and is only partly in the GA (token is in coverage gaps, not in X-1).

**Y-6 Retained module-signing key → signed-module persistence (Medium/High, post-root).**
Build-machine compromise (same user) → `signing_key.pem` (B-07) → sign a module → deliver after
any root foothold (or through a future out-of-tree module recipe/kernel pin change) → the
installed init sets `sig_enforce=1` and trusts exactly that keyring → the module loads on every
EmberOS built from that kernel and survives A/B rollback (modules in the other root are signed
and accepted). Delivery still needs root or a release, so this is a persistence/evasion chain
dominated by T-01, not a new entry path. Confirmed-by-artifact (stat only).

**Y-7 Update hardening downgrade enables later chains (Medium).**
1.1→1.2 (the headline path) → boot options preserved (A-07) → no `lockdown=integrity`, no early
`audit=1` (auditd still enables auditing later; review 09) → a later root-level payload (X-2/X-3)
runs with lockdown none and weaker early audit → feeds X-8. On 1.0, the setuid window also
breaks sudo until restart (U-04, and the `sudo-gap` limit omits emberos). The GA covers the
downgrade in X-6, but its effect on the *other* chains is not drawn.

**Y-8 Admin lockout → no recovery (Medium).**
Network peer sends 5 bad passwords (SSH password or recweb `su`) → faillock locks the admin
account 10–15 min, repeatable (H-03) → on a headless server whose root is locked and has no
key/password and whose console is BMC-only, the only recovery is waiting or console access
(X-10). Pubkey SSH and a root password are breakers. This is X-4's lockout leg composed with
X-10's recovery gaps; the GA keeps them in separate rows.

**Y-9 Disk fill from ordinary operation → audit SUSPEND and update failure (Medium).**
Mutable update retains 583 MB and has no preflight (U-03) + shared `/var` holds Recipe store,
journal, audit logs and backup restore nesting (W-03/W-05) + no per-user workload caps (M-03)
→ `/var` below 50 MB → audit SUSPEND (D-04) and ENOSPC mid-update (X-6) → X-8's evidence loss.
This supplies the missing disk-fill source for X-8's second half.

**Y-10 Agent persistence before the A/B lock (High within a grant).**
Agent with a `change` grant (M-04) → install into the spare root (`recipe.install`,
`recab.boot-other` allowed) → boot it → the spare root's own `/usr/bin/recipe` runs
`repair-modes` chrooted as initramfs root, read-write, before `blockdev --setro` (B-06,
`init_installed.template:350-413`) → it can write the other root, shared `/var`, the ESP and read
`disk.key` → persistence and boot-chain tamper survive the rollback the agent model relies on
(M-05). Breakers: the helper op table and kept-service blocklist do not cover this path.
needs-runtime for the exact binary behaviour; confirmed-by-code for the ordering.

Conditional variants, not new chains: foreign fallback overwrite (`INSTALL-10`, availability
only); cloned machine identity after restore (`CRYPTO-11`, Low); R13/R14 Ginux image-unpack
symlink fixes present in the pin but untested (review 08) as a variant of X-7.

---

## 5. Attack graph and the minimum cut

### 5.1 The graph

```
 entry edges                       convergence                     permanence upgrades
 X-1 release key  ───────────────► sign any release ─────────────► fleet root
 X-2 recipe index ──────────────┐
 X-3 agent UID (grant) ────────┐ ├──► ROOT ──► read release key ──► X-1
 X-4 network 22/9090 ─────────┘ │            ──► write ESP ────────► X-5
 X-5 ESP/physical ─────────────┘            ──► read disk.key ─────► permanent data
 X-7 local user ───────────────┘            ──► erase audit ───────► X-8
                                           ──► damage/omit backup ─► X-9/X-10
 X-6 power/hardware ──────────────────────────────────────────────► brick / silent downgrade
```

Two structural facts matter more than any single chain:

1. **Six independent entry edges** (release key, recipe index, agent UID, network, ESP/physical,
   local user). Everything else is a consequence or an amplifier. A cut is useful only if it
   removes entry edges; patching post-root nodes (audit, backup, watchdog) reduces damage, not
   entry.
2. **The permanence upgrades are cyclic back into the entry set.** Any root compromise can read
   the release key (same user), write the ESP (root), read `disk.key` (root), and erase audit.
   That is why rollback and reinstall are not a recovery story: the A/B net only undoes the root
   image, not these shared/permanent credentials. This is the graph form of assumption-hunt
   items 2, 4 and 12 in the GA.

### 5.2 Control → chain matrix

`●` breaks the chain, `◐` shrinks it, `○` detects only.

| Control | X-1 | X-2 | X-3 | X-4 | X-5 | X-6 | X-7 | X-8 | X-9 | X-10 |
|---|---|---|---|---|---|---|---|---|---|---|
| C1 root key + encrypted release key + honest revocation (T-01/T-02) | ● | ◐ | ○ | ◐ | ◐ | ◐ | | | | |
| C2 signed boot chain / hash-pinned UKI + Secure Boot (B-01) | ◐ | | ◐ | | ● | ◐ | | | | ◐ |
| C3 signed index + pinned egress + RPM sigs + approval (P-01/P-02/P-03/P-06) | | ● | ◐ | | | | ◐ | | | |
| C4 token-bound, short-lived grant (M-04) | | | ● | | ◐ | | ◐ | ◐ | | ◐ |
| C5 loopback recweb + sandbox split + key-only SSH + faillock scoping (M-02/H-03) | | | | ● | ◐ | | ◐ | ◐ | | ◐ |
| C6 remote audit + `-e 2` + server auditd.conf (D-01/D-04) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ◐ | ○ | ○ |
| C7 power-cut cells + mutable trial + preflight + orphan sweep + `.previous` (U-01/U-02/U-03/A-01/A-21) | | | | | | ● | | ◐ | ◐ | ◐ |
| C8 TPM/network unlock + header backup + disk-key rotation + console order (Q-09/B-10/B-11/B-04) | | | | ◐ | ◐ | ◐ | | | | ● |
| C9 sysctl profile + service sandbox drop-ins + per-user caps (K-01/M-01/M-03) | | | ◐ | ◐ | | | ● | ◐ | | |
| C10 stage shared `/etc`/`/var` writes or stop claiming rollback (M-05) | | ◐ | ◐ | | | | | | | ◐ |

### 5.3 Minimum cut

The cut is tiered because X-1 dominates: a release-key holder can sign a release that removes
any downstream control, so **no downstream set is a true cut while C1 is open**.

- **Tier 0 (dominating): C1.** It is first not because it is the most likely, but because every
  other fix is delivered through it and it is the only edge that re-opens all others. The
  recovery half (root key + published empty revocation floor) matters as much as encryption:
  without it a leak is irreversible on 1.0/1.1/1.2 alike.
- **Tier 1 (the agent model, 3 controls): C4 + C2 + C10.** C4 makes the human question
  enforceable; C2 makes boot persistence require an offline signing key the agent does not have;
  C10 makes the shared-state truth explicit or stages it so rollback means something. Without
  C10, even C4 is undermined because a legitimate prepare-level install persists past rollback.
- **Tier 2 (network-facing server, 2 controls): C5 + C6.** C5 removes the wildcard/broker
  surface and the lockout oracle; C6 is the only control that observes any of X-1…X-10 after the
  fact (and root can erase local logs, so remote forwarding is the material part, not `-e 2`
  alone).
- **Tier 3 (resilience and operability): C7, C8, C9, C3.** C3 is here only because X-2's
  prerequisite is a catalog compromise, not a normal-user action; if the catalog is considered
  in scope it moves to Tier 1. C7/C8/C9 close X-6/X-10/X-7 and reduce X-8/X-9.

The GA's "smallest set" names C1-like trust, boot signing, recipe, grant, recweb/SSH, audit. I
agree on the members and would (a) put C1 strictly first, (b) add the shared-state control
(C10) that the GA carries as M-05 but not as a leverage control, and (c) label C6 as detection,
not prevention.

---

## 6. Prerequisite and assumption audit

| Chain | Prerequisite | Is it present out of the box? | Disclosed? | Notes |
|---|---|---|---|---|
| X-1 | shell as owner user / stolen builder | The owner account runs agents; key is plain | Partly (`SECURITY.md:31`), not as a limit | Highest realism among the High chains |
| X-2 | index/catalog compromise or added source | No; source add writes before showing keeper | No | Bounded for release-carried system groups only by name; P-09 removes that bound |
| X-3 | active grant + change level | A grant is normal for agent work | Grant text discloses per-UID | Not a bug in the helper's own terms; a design risk |
| X-4 | sshd enabled or 9090 opened | sshd off, 9090 closed | Password auth disclosed | Needs an operator action; docs encourage both |
| X-5 | physical access or root/code-exec | Encryption preselected, so the target exists | Boot-files consequence undisclosed | Any root chain upgrades to permanent data loss |
| X-6 | power loss / disk full / bad kernel | Eventual on a server | Partly | The exact failure A/B exists for is untested |
| X-7 | local code exec | Any service/user | No-mac disclosed | Enabler, not standalone |
| X-8 | any local user or network noise | Yes | No | Audit volume self-destructs by design |
| X-9 | operator follows docs | Docs are the shipped guide | No backup-manual limit | The likeliest outcome is no backup at all |
| X-10 | power event, disk fault, lost passphrase | Eventual | Hardware/vm limits only | Preselected encryption makes it the default server |

Assumption that survives all chains: **the attacker needs an edge into the machine**; there is no
chain that starts from nothing. The strongest edges in order of realism are X-8 (any local user),
X-1 (agent/owner account), X-3 (active grant), X-9 (operator), X-6 (power), then the network and
physical edges. This ordering argues for treating the *agent account* and *shared state*, not the
network perimeter, as the primary boundary.

---

## 7. Disagreements and corrections to the Grand Adjudicator

1. **X-1 mixes two chains.** P-04 (`apply-release` unverified) needs root already; move it to a
   separate "already-root → unsigned base" chain or to M-05/M-10 context. X-1 proper is
   T-01/T-02/T-03.
2. **X-8 keeps a false arrow.** "rotate away → fill /var → SUSPEND" is impossible from rotation
   alone (40 MB bounded). Split into evidence-erasure (flood) and availability-loss
   (independent disk fill).
3. **X-6 must say "without AB-2"** explicitly, and the appendix/CHAIN-6 text in the corpus must
   be edited. The GA's contradiction matrix #2 and review-error #1 say it; the X row does not.
4. **X-4's "permanent" and brute-force framing** are already corrected in contradiction #24 and
   review 07/10, but the X row still reads as permanent and guessable. Use "repeatable 10–15 min
   lockout" and "phish/MITM/weak password/parser bug", not brute force.
5. **X-10 attributes "backup lacks /etc" to W-05.** It is BACKUP-6 (home-only), grouped as
   Low/Info in the ledger; W-05 is the missing backup scenario.
6. **X-2 lists SHA-256 pins as a breaker** under a prerequisite where the pins are attacker-chosen.
7. **The GA's leverage list omits C10 (shared-state staging / honesty).** M-05 is in the ledger
   but not in the "smallest set", although it is the reason rollback fails as a security boundary
   in both X-2 and X-3.
8. **The GA does not draw the publish-token edge (Y-5)** even though it records the token exposure
   in coverage gaps. Combined with the plain release key it is the complete fleet-compromise
   path, not a Low residual.
9. **Minor:** X-7's row credits "wheel guard (M-03)" as a step; state that wheel already has
   password sudo so the increment is passwordless/shared-uid, or the chain overstates it.

---

## 8. Confidence and open questions

- Confirmed by my own re-check: entry format, no-root revocation state, per-UID helper, system
  `--approve` refusal, AB-2 refutation, mutable no-trial, encryption default, unsigned index,
  port-only egress, kept-index release refusal, recweb unit, init shell/warnings/repair order,
  disk-key slot scope, console ordering, sshd-off default.
- Confirmed-by-corpus only: physical/BMC prerequisites, firmware/loader behaviours, hardware
  gaps, the GH-token exposure detail (not re-checked), prebuilt origin, real-server behaviour.
- Needs-runtime: torn-ESP outcomes, power loss mid-apply, recweb end-to-end, SSH login/faillock
  behaviour, boot of md/LVM or multipath roots, Y-10's exact `repair-modes` effect.
- Needs-hardware: BMC/watchdog/EDAC/storage/NIC behaviour, Secure Boot firmware paths, TPM.
- Open: whether the owner treats the agent account as trusted (which would make X-3 a design
  choice, not a boundary) and whether mutable is a supported server mode (it decides X-6's
  severity).

---

### Summary

- All 10 GA chains reproduce as real compositions; none rests on a formally refuted finding in
  the GA's own X rows, but raw CHAIN-3/4/5/6/10 still carry refuted links (MCP-2, AUTH-2,
  AUTH-10, AB-2, CRYPTO-7) that must not be copied forward.
- Corrections: X-1 mixes P-04 (needs root) into the key chain; X-8's rotate→fill arrow is false;
  X-6 needs an explicit "without AB-2"; X-4 is a repeatable 10–15 min lockout, not permanent and
  not brute-forceable; X-10 cites W-05 where it means BACKUP-6.
- Ten missing compositions were added (Y-1…Y-10); the highest value are Y-5 (release key +
  publish token), Y-1 (unverified installer payload), Y-3/Y-4 (console → live/initramfs root →
  ESP rewrite), and Y-10 (agent persistence before the A/B lock).
- Leverage: T-01 dominates every chain because it is the delivery root of every other control.
  The practical minimum cut after it is signed boot chain + token-bound grant + honest/staged
  shared state (agent model), then loopback recweb/key-only SSH plus remote audit (server).
- Written to `/tmp/opencode/ember-audit-huge/lenses/attack-graph.md`.
