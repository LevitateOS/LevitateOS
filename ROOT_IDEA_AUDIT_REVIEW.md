# Review of ROOT_IDEA_AUDIT.md

An adversarial review of `ROOT_IDEA_AUDIT.md` as committed in `3aae1162`, made on 2026-12-21 at
`62a3ccf0`. Findings and recommendations only; every decision is the owner's.

How it was checked: the cited files were read, and the install scripts of the locked Fedora
packages were read from the local package cache (`rpm -qp --scripts`). Nothing was built, booted or
run as root. Confidence marks: *confirmed-by-code*, *confirmed-by-doc*, *confirmed-by-artifact*,
*inferred*, *needs-runtime*, *owner decision*.

## Bottom line

**Partly sound.** The baseline picks real subjects and most of its line references are right. But
only part of one of its three verdicts holds.

1. **Marked AI and recab:** two ideas judged as one. recab is a good idea. The mark is **Can't tell yet**, because the baseline's own test for being wrong has not been run.
2. **Mutable:** the "once" condition is not in the record. Mutable was an explicit opt-in, not a fix for small disks. **Can't tell yet**, until the owner says who it is for.
3. **Package effects:** the verdict is **refuted**. Its replacement would not remove the work, several of its examples are our own security policy and not package scripts, and its claim about signatures is wrong for the build.

## Corrections

| Baseline finding or verdict | Your verdict | Evidence | Suggested correction |
|---|---|---|---|
| §1 verdict "Good idea" for mark + recab together | Overstated | Nothing is built (`docs/ai-accounts.md:3`); the root tests are open (`:208-211`, `:316-327`); hole 3 has no fix (`:245-251`) | Split it: recab "Good idea", mark "Can't tell yet" |
| §1 recab is the undo for the AI's system work | Overstated | `docs/ai-accounts.md:133-134` counts services and the firewall as undone by recab; `/etc` is shared by both roots (`tools/recab/REQUIREMENTS.md:268-272`) | Say that lasting service and firewall changes are outside the net, and that the AI design assumes otherwise |
| §1 the recmcp chat question is superseded as the safety | Confirmed | `docs/ai-accounts.md:15-17`, `:95-98` | Keep |
| §1 the grant, helper and approvals disappear; do not harden them | Overstated | The design says a call from *inside a mark* needs no grant (`:95-98`). It does not say what an unmarked call does. AcornOS may have no place for the check (`:309-311`) | Mark the removal as inferred. Small safety fixes to the shipped grant remain worthwhile until the mark exists |
| §2 mutable existed because 20 GiB roots did not fit | Refuted | `git show 556cf228:README.md` (2026-02-15), lines 7 and 15: "an explicit opt-in for daredevils", "explicitly unsafe" | Remove the "once" condition |
| §2 A/B now fits the 32 GB minimum disk | Confirmed for installing | `tools/recpart/src/policy.rs:99-107`: 25,602 MiB, about 26.8 GB | Add that updating on an 8 GiB root is unproven; see below |
| §2 verdict "Good idea once" | Can't tell | No condition is recorded; the owner asked for full release engineering for mutable (`docs/product-handoff.md:132`) | "Can't tell yet"; the missing fact is who needs one root, and why |
| §2 mutable is a second full update path | Overstated | "The same operation serves both kinds of installation. Only the root differs" (`docs/release-engineering.md:177`) | Say it adds a boot step, a recovery path, an app and test cells around one shared engine |
| §3 verdict "Bad idea" | Refuted | Groups are set up on the installed system, without `dnf` (`recipes/network.rhai:15-17`; `distro/builder/os-recipes/root-effects.rhai:3-12`) | "Good idea" with a missing completeness check |
| §3 package signatures are skipped | Refuted for the build, confirmed for installs | Lock: `xtask/src/tasks/base.rs:627`, `:1155-1183`. Install: `tools/recipe/src/helpers/rpm_package.rs:1-4` | "Checked when the lock is made; not checked again when Recipe installs" |
| §3 PAM, SSH and audit code would disappear | Refuted | Fedora's scripts do not produce those settings; see section 3 | Move them out of the "disappears" list |
| §3 hand-replay is 891 lines | Overstated | 516 and 375 lines are right, but the total includes our own policy, AcornOS's BusyBox links and the core-utilities swap | Give the counts without calling them all replay |

## Section 1: the marked AI, root and recab

**Is it the root?** It is two roots. recab answers "how do we get back?". The mark answers "how does
the AI get root without a password?". Each can be reversed without the other, and recab shipped
before the mark was designed. Joining them lets recab's strength carry an untested design.

**Is the verdict supported?** Not for the mark. The baseline says it is wrong if "root tests show
the mark cannot be made sound". Those tests are the open fact, and the method's verdict for that is
"Can't tell yet". The fact to settle: *does the check inside sudo see the mark, and does the root
work it starts stay where the kill switch can reach it?*

- If yes: good idea at the level the owner accepted.
- If no: the simpler route is a time-limited permission for the whole account, which recmcp already has in a narrow form.

One weakness holds either way. A program running as the person may ask for a mark too
(`docs/ai-accounts.md:71-73`, `:162`). So the mark does not stop a program that aims at it. It adds
a record, a notice and a stop button, and it defeats programs that only try plain `sudo`. The
baseline gives passwordless `sudo` one table row and never says what the mark adds over it.

**Citations.** Trace steps 1 to 7 cite the right sections. `tools/recmcp/src/grant.rs:640-669` and
`helper.rs:15-20` say what is claimed. "Built instead of bought does not fit" is too generous: the
fixes in §11 need our own launcher, terminal relay, compiled check, record of root work and
separate journal.

**Alternatives missed**
- A time-limited, whole-account `sudo` permission that the person switches on, with a log.
- Marks only for agents the system itself starts. Nothing of the person's can pass as those (`docs/ai-accounts.md:64-65`), though hole 3 weighs most there.
- Saving `/etc` when a mark starts. It would close the largest gap in the undo.

**Harm happening now.** Fair, but it leaves out that the grant tells the person every program of the
account can use it (`tools/recmcp/src/grant.rs:894-900`).

## Section 2: mutable beside A/B

**Is it the root?** Yes; it is a real choice near the top.

**Is the verdict supported?** No. "Good idea once" needs a condition that justified the idea and is
gone. The baseline names disk size and cites `docs/website/src/releases/levitateos-1.2.json:18`.
That line is about A/B sizes and does not mention mutable. The repository tells another story:

- February 2026: A/B is the default; mutable is an opt-in, "unsafe if you let an LLM author recipes without review" (`git show 556cf228:README.md`, line 7).
- 2026-11-15: mutable updates become "a first-class track, not an afterthought" (`docs/product-handoff.md:69`; first in commit `8822f0d5`).
- 2026-12-14: the owner settles that recab is in the base of both modes (`:68`, `:215`). That is not a decision on mutable's rank, though the baseline says mutable was made first-class on that date.

So it went from "unsafe with an AI" to "first class", and no reason was found. The better question
is why a system built for an AI administrator promises equal care to a mode without its main safety
net. That fits "serves no purpose here" better than "good idea once".

**The one fact needed** (*owner decision*): who is one root for? If nobody in particular, it is a bad
idea for LevitateOS and A/B alone is simpler. If there is a real group, it is a good idea for them
and its update gaps are ordinary work.

**Non-disk reasons the baseline missed**
- Disks between about 10 and 25 GiB still fit only mutable by the tool's own arithmetic, though they are below the stated 32 GB minimum.
- Mutable was the recorded fallback if a shared, writable `/etc` had been refused (`docs/production-readiness-designs/README.md:147`).

**Does A/B fit 32 GB?** To install, yes: 1 GiB boot, two 8 GiB roots and 8 GiB for `/var` come to
25,602 MiB. A full desktop install takes about 6,000 MiB of a root (`tools/recpart/src/policy.rs:121-137`).
An 8 GiB root then has room to stage new versions of about 40 % of its files (`:143-145`), and Recipe
refuses a change that does not fit (`:138-141`). Whether a large monthly update fits is
*needs-runtime*. That test must come before "A/B only".

**The Ember findings** are real, but not all belong to mutable:
- UPD-1, UPD-2 and UPD-6 do. UPD-3 is about its updater.
- UPD-5 is about resuming the installer's download of software parts (`tools/recstrap/src/bin/recsetup/plan.rs:314-318`), in either mode. "UPD-1–UPD-6" should leave it out.
- The lost set-user-ID bits in UPD-4 also affect A/B when updating from 1.0 (`docs/release-engineering.md:194-199`).
- A/B has gaps of the same kind: its power cuts are untested (A-01) and so are its encrypted updates (A-04). The baseline does not say so, which makes the comparison look more one-sided than it is.

**Citations.** `docs/release-engineering.md:218` is accurate, and the next lines matter: the updater
says so before the first update, and the old kernel stays as a fallback (`:219-220`).
`docs/production-readiness-designs/09-recipe-root-safety.md:125` is accurate.

**Cost missed.** "A/B only" does not say what happens to computers already installed with one root.
They cannot get a second root without repartitioning. They need an end date or a reinstall path.

## Section 3: package effects

**Is it the root?** No. It is one part of a larger choice: Recipe is the only package manager, so
packages are placed without their scripts wherever they are installed. The baseline looks only at the
image build.

**The decisive test.** Reverse the choice and see what goes. Of the locked packages, 27 of 197 in the
base and 89 of 859 in the desktop set have an install script or trigger (*confirmed-by-artifact*).
The 89 are installed by Recipe on the person's own computer. `dnf` in a build sandbox never touches
them. The project would have two methods in place of one.

**What the scripts would really do.** The baseline lists these as effects `dnf` would supply:

| Function in `rpm-effects.rhai` | What Fedora's script does | Would `dnf` replace it? |
|---|---|---|
| `pam_stack` (112) | Selects the `local` profile with one feature, `with-silent-lastlog`; lockout is optional there and stays off. Password quality is on | Partly; the lockout is ours |
| `sshd_hardening` (156) | Nothing of the kind | No, our policy |
| `audit_rules` (277) | Installs `10-no-audit.rules`, which stops call auditing | No, the opposite of ours |
| `locale_archive` (260) | Keeps a second hard link that we delete to save space | No |
| `ca_trust` (321), `hardware_database` (241), `crypto_policies` (214), `trust_module` (203) | The same job | Yes |
| `sysusers` (455), `presets` (86), `runtime_links` (71) | The same job, broadly | Mostly |

**"The audits repeatedly found" these gaps** is overstated.
- The two LevitateOS audits of December do not report this list. A search for hardware database, certificate store, presets and scriptlets finds nothing in the later one, which is the one the baseline says it read.
- The missing certificates come from `docs/product-handoff.md:209`, and the `/var/run` links from the 1.2 release notes.
- The missing hardware database was an AcornOS finding (`docs/production-readiness-audit.md:171`), caused in part by a package that was not locked.
- In the Ember audit, presets were cut to Low as overstated, and the account finding is marked latent. `dracut` in the image is a package choice, not a missed script.

The failure class is real. Its size is not what the baseline says.

**`apk` already runs in the build.** The AcornOS base is installed by `apk.static add` with
`--no-scripts` (`distro/builder/os-recipes/alpine-apk-base-tree.rhai:53-61`), and `apk` checks each
package's signature there (`:43-49`). So:
- The baseline is wrong that AcornOS's packages are unpacked without `apk`.
- `README.md:15` and `docs/product-handoff.md:129`, "never run, here", are not literally true today.
- `docs/desktop.md:90` records that `apk` can run scripts without root. A trial is cheapest on AcornOS, not on Fedora.

**What does the owner's rule forbid?** As written, both: "here or on an installed system". The
baseline marks this correctly as the owner's to change. The evidence offered is not strong enough
to ask for it.

**Would the sandbox route work?** Offline: probably, since every package is pinned and stored.
- Plain `rpm --root` would do; the package list is already solved. The baseline missed this simpler form.
- Scripts expect root and a changed root directory, while these recipes run as an ordinary user (`rpm-effects.rhai:274-276`).
- Some scripts start services or save a random seed, which works against repeatable builds.
- Clean removal afterwards is untested. All of this is *needs-runtime*.

**Alternative missed.** Have the lock generator list every package that has a script, and refuse a
new one until somebody marks it as handled. It costs about 116 decisions once, covers the image and
the installed system, and leaves the owner's rule alone.

**Harm happening now.** "Skipped package signatures" should read "not checked again at install".

## Factual and citation errors in ROOT_IDEA_AUDIT.md

1. §3, trace step 5 and the Machines table: signatures are "skipped" and the SHA-256 pins are "the only authenticity check". They are checked before the pins are written.
2. §2, trace steps 1 and 2: the disk-size origin of mutable has no source.
3. §2: mutable made "first-class on 2026-12-14". The text dates from 2026-11-15; December settled only where recab is installed.
4. §2: "UPD-1–UPD-6" as mutable gaps includes UPD-5, which is not one.
5. §3, "Disappears": lists PAM, SSH, CA trust and crypto policies for the Alpine file too. That file has none of these; it holds accounts, BusyBox links, audit rules and core utilities (`distro/builder/os-recipes/alpine-apk-package-effects.rhai:40-49`).
6. §3: the Levitate audits as a source for the list of missed effects.
7. §3: "unpack RPM/APK payloads"; the APK base is installed by `apk`.

Checked and correct: the 516 and 375 line counts; the function line numbers in `rpm-effects.rhai`;
`docs/release-engineering.md:203-228`; `docs/product-handoff.md:69`, `:132`, `:213-227`;
`levitateos-1.2.json:18` for the sizes; and the recmcp references.

## Missed root ideas

- **Every shipped program waits for a whole release.** This should have been judged. Recipe exists to end the wait on maintainers (`docs/product-handoff.md:18`), yet the shipped browser waits up to about four weeks for a routine fix (`docs/support-policy.md:22-24`). Judged "Bad idea" in the independent audit.
- **The undo stops at settings.** The baseline notes the edge but treats it as documentation. It is the main weakness of the central idea, and the AI design is built on the opposite assumption.

The other skipped candidates were rightly skipped. Recipe as the only package manager and the
independence of the system are given. Ginux, the login screen and the prebuilt parts are smaller choices.

## What the baseline got right

- recab is the safety net, and a chat question is not one.
- The mark is a tripwire and must not be sold as a wall.
- Mutable gives up the product's main safety net, and that deserves an owner's answer.
- Hand-written setup can miss things without anyone noticing.
- It keeps already reversed ideas out of its findings, and marks its challenges as the owner's call.

## Recommended next steps

Recommendations, not decisions.

1. **Correct the AI design** (`docs/ai-accounts.md` §7): lasting service and firewall changes are not undone by going back. Then decide whether `/etc` is saved when an AI session starts.
2. **Run the root tests for the mark** before any of it is built. Until it exists, keep making small safety fixes to the grant that ships.
3. **Owner question:** who is the one-root install for? Before choosing A/B only, test a large update on 8 GiB roots.
4. **Do not move the build to `dnf`** on this evidence. Add the script list to the lock generator.
5. **Owner question:** may stand-alone programs, Firefox first, update between releases from a signed list?
6. **Correct the sentence** that `apk` never runs here, or limit it to the installed system.

## Not verified

The mark, updates on 8 GiB roots, power cuts, and running package scripts in a sandbox all need a
build, root or a virtual machine. The 116 scripts were counted, and only those named above were read.
