# Root idea audit

Judges whether the central ideas are good, not whether the parts are well built. Findings only:
nothing here is a decision or a task until the owner says so.

This is an independent second audit. It does not replace `ROOT_IDEA_AUDIT.md`; the review of that
file is `ROOT_IDEA_AUDIT_REVIEW.md`. Confidence marks: *confirmed-by-code*, *confirmed-by-doc*,
*confirmed-by-artifact* (read from a pinned package or a published release), *inferred*,
*needs-runtime*, *owner decision*.

## LevitateOS: undoing an AI administrator's mistakes with a second system root

- **Verdict:** Good idea
- **In one sentence:** Letting the AI change the copy that is not running, and falling back to the copy that last worked, is the right net for the system itself; but the net stops at `/etc`, where much of an administrator's daily work lands, and nothing saves `/etc` before the AI changes it.
- **Decision:** Open
- **Audited:** 2026-12-21, at `62a3ccf0`
- **Covers:** recab, the shared settings layer, `/var` and homes as the undo for AI mistakes, on LevitateOS A/B installs. EmberOS and AcornOS share it and were not checked separately. How the AI gets root (`docs/ai-accounts.md`) is only touched on here.
- **Read:** `README.md`, `docs/product-handoff.md`, `docs/ai-accounts.md`, recab's requirements REQ-1 to REQ-9, the settings code in recab, the service and firewall code in recmcp, the owner decisions of 2026-12-07. Nothing was built, booted or run as root.

### The real problem
A person hands the running of their computer to an AI that will sometimes get it wrong, and needs to get back to a working computer afterwards.

### The root idea
To make an AI administrator's mistakes undoable, the system keeps two copies of the operating system, lets changes go only into the one that is not running, and starts the last working one again when the changed one fails.

### Trace
1. Copy, one-time start, "last root that finished starting" default, held-back starts → the changed copy may be broken. *Consequence* of keeping two copies (`tools/recab/REQUIREMENTS.md:75-79`, `:139-163`).
2. Booted root locked, other root open → a change must not hit the system in use. *Choice*, and the owner's own words (`docs/product-handoff.md:59-64`). *Owner decision.*
3. One settings layer for both roots → a locked root cannot save Wi-Fi, passwords or services, and a person's settings must survive a swap. *Consequence* of step 2 (`tools/recab/REQUIREMENTS.md:268-272`). Sharing it was accepted by the owner (`docs/production-readiness-designs/README.md:147`).
4. `recab settings reset`, `restore`, and the "shipped settings" boot entry → the shared layer is outside the net, so it needed its own way back. *Consequence* of step 3 (`tools/recab/REQUIREMENTS.md:273-282`).
5. Two copies at all → "if the agent fucked up in one then we can go back to the previous one" (`docs/product-handoff.md:20`). *Choice* that answers a real *need*.

Read back down, the chain holds for software and the base. It breaks for settings. The need is "undo the AI's mistake"; step 3 moves a whole class of mistakes out of reach of steps 1 and 2, and step 4 gives them only a partial way back.

Kinds considered:
- *Guarding or explaining*: does not fit. This makes the danger undoable, which is the better answer.
- *Built instead of bought*: nearly fits; filesystem snapshots exist. See the alternatives.
- *Wrong mechanism*: fits for settings only, not for the system.

Rejected as the root: **how the AI gets root** (the mark in `docs/ai-accounts.md`), the strongest candidate of a different kind. It is a design with nothing built (`docs/ai-accounts.md:3`) and rests on root tests nobody has run (`:208-211`, `:316-327`). It also sits below this idea: it argues that passwords can go *because* recab brings the system back (`:15-17`). The review gives it its own verdict.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| Two roots, copy, one-time start, fallback | Undo changes to the system | The premise, `docs/product-handoff.md:14-20` | Yes |
| Held-back start (compares failed services) | Catch a root that starts but works worse | An AI's bad change often still boots (*inferred*); REQ-6 | Yes |
| Shared settings layer | Save settings while the root is locked | 1.0 could not save Wi-Fi or passwords, `README.md:176-178` | Yes |
| `before-<serial>` settings copy and `restore` | Bring back `/etc` | Saved only by `recab update`: `tools/recab/REQUIREMENTS.md:217-219` | Yes, but taken at too few moments |
| `recab settings reset PATH` | Return one file to what the release ships | REQ-8 | Yes; it does not return the person's own earlier version |
| "Shipped settings" boot entry | Get in when a setting breaks both roots | REQ-8 | Yes |

### Why it holds up, or doesn't
- **Best case:** It covers the failures that hurt most (a system that will not start), works without the AI, needs no special filesystem, and a copy on its own partition survives damage to the other filesystem.
- **Confirmed:**
  - `/etc` is one layer shared by both roots and "survives every copy and update" (`tools/recab/REQUIREMENTS.md:268-272`). *Confirmed-by-doc.*
  - `recab settings` has only `reset` and `restore`; there is no command to save (`tools/recab/src/main.rs:251-265`). *Confirmed-by-code.*
  - The AI's firewall changes are also made permanent (`tools/recmcp/src/ops/system.rs:499-508`), and it can enable and disable services (`:269`). Both are kept in `/etc` by firewalld and systemd (*inferred* from how those programs work).
  - `docs/ai-accounts.md:133-134` lists "services, the firewall" as work "that recab undoes by going back". For anything that lasts past a restart, that contradicts REQ-8 and `docs/product-handoff.md:30`.
- **Inferred:** Settings are a large share of what an AI administrator changes. No usage data exists.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| Keep two roots and save `/etc` when an AI session starts, or before a batch of its changes | Small: the copy and restore code exists (`tools/recab/src/settings.rs:585`). Needs a naming and clean-up rule, a restore that works at the next start, and account files handled as now | Nothing in the design; `/var` and homes stay outside |
| Copy-on-write snapshots (btrfs) in place of two roots | New filesystem, reinstall, rewritten boot path; the project rejected it for mutable installs because the root is ext4 (`docs/production-readiness-designs/15-mutable-updates-and-updater.md:112`) | Separation of the two filesystems; the settled "booted locked, other open" rule |
| Separate `/etc` per root | A swap would then undo settings too | New Wi-Fi networks, passwords and users vanish on a swap; reopens an owner decision |
| One root and good backups | Least machinery | Getting back quickly when the system does not start; the product's premise |

Pick: **two roots plus a settings save point**, because it keeps the settled design and closes the one gap with code that already exists.

### What disappears, and what stays
Everything stays. No unneeded machine was found. What goes is the claim that going back undoes services and the firewall.

### Next step
- **Do first:** correct `docs/ai-accounts.md` §7 on services and the firewall, because "no question asked" is justified there by recab undoing them.
- **Right either way:** decide when `/etc` is saved. A new AI session is a natural moment, and the planned launcher would know when one starts.
- **This audit is wrong if:** a record of real AI administration shows settings are rarely what goes wrong, or that `reset` to the shipped file is nearly always enough.

### Harm happening now
- An AI allowed to make changes can alter services and the firewall with no saved earlier state, except the copy from before the last `recab update`. *Confirmed-by-code*; no incident known.

### What changed since the last audit
None: first independent audit. The baseline names the shared-`/etc` edge, but not that the AI design relies on the opposite.

## LevitateOS: every shipped program waits for a whole signed release

- **Verdict:** Bad idea
- **In one sentence:** Freezing the base, Plasma and its libraries together is sound, but applying the same freeze to programs that stand alone, the browser above all, recreates the wait on a maintainer that Recipe was made to end; a separately signed update for those programs meets the same need.
- **Decision:** Open
- **Audited:** 2026-12-21, at `62a3ccf0`
- **Covers:** the rule that shipped software changes only with a release, on LevitateOS. It does not judge signing, the channel or the release gate. AcornOS shares the rule and has the same browser question; EmberOS has no browser.
- **Read:** `docs/release-engineering.md` §1 to §8, `docs/support-policy.md`, `docs/product-handoff.md` §1a and §2.4, Recipe's source rules, the builder's list of release recipes, `recipes/firefox.*`, `recipes/chrome.rhai`, release dates from the GitHub API. Nothing was installed or run.

### The real problem
People need fixes to the programs they use soon after those fixes exist, without programs that depend on each other falling out of step.

### The root idea
To keep shipped software consistent, the system changes all of it, stand-alone programs included, only when one complete signed release is published.

### Trace
1. Recipe refuses a catalog version of a program the release carries → the release's copy must win (`tools/recipe/src/sources.rs:180-188`). *Consequence.*
2. Each release carries the recipes of every package group, "apps such as konsole included" (`docs/release-engineering.md:314-321`) → base and groups come from one package snapshot (`:19-21`). *Choice*, decision 7. *Owner decision.*
3. Firefox's own updater is off (`recipes/firefox.rhai:53-54`, `:73`) → Recipe is meant to update it. *Consequence*; but by step 2 Recipe may not do so between releases.
4. The release is therefore "the security channel for everything the system ships" (`docs/support-policy.md:24`) → one person builds, tests and signs it (`:19`). *Consequence.*
5. Programs that share libraries must match → *Need*. It is real for the base, Qt and Plasma. For Firefox the group pins two packages, `firefox` and `mozilla-filesystem` (`recipes/firefox.pins`), and depends on one shared library group (`recipes/firefox.rhai:47`).

Read back down: "programs that share libraries must match" leads to freezing the set that shares them. It does not lead to freezing everything shipped.

Kinds considered:
- *Too general*: fits. One rule made for tightly linked packages covers loosely linked ones.
- *Wrong problem*: nearly fits. The rule solves consistency; what people lack is speed.
- *Too early*: does not fit; releases exist and are in use.

Rejected as the root: **a small project with one signing key**. It explains why releases are slow, not why the browser must wait for one. More hands would shorten the wait and leave the rule in place.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| Release-carried recipes for base, libraries, Plasma, drivers | Keep linked packages in step | One snapshot, `docs/release-engineering.md:19-21` | Yes |
| The same rule for stand-alone apps | The same | None found for Firefox: two packages pinned | Probably no |
| Refusal of the catalog's copy | Enforce the rule | `tools/recipe/src/sources.rs:180-193` | Smaller: linked groups only |
| Out-of-band releases for urgent fixes | Shorten the wait | `docs/support-policy.md:14`, `:21` | Yes, for the base and kernel |
| Firefox policy that turns its updater off | One owner for updates | `recipes/firefox.rhai:73` | Yes, once Recipe can update it |

### Why it holds up, or doesn't
- **Best case:** One tested set, one signature, and few combinations to support. A person or their AI can still use a recipe folder of their own (`tools/recipe/src/sources.rs:190`). LevitateOS has also released quickly of late.
- **Confirmed:**
  - Recipe exists because "we had to wait on human maintainers to update the package" (`docs/product-handoff.md:18`). *Confirmed-by-doc.*
  - Routine Firefox fixes wait for the monthly release, "at most about four weeks away" (`docs/support-policy.md:22`), and Firefox has "no fast path" (`:24`). *Confirmed-by-doc.*
  - LevitateOS serials 1 to 4 were published on 2026-11-18, 12-15, 12-17 and 12-19, so the first wait was 27 days (GitHub API). *Confirmed-by-artifact.*
  - Chrome is a catalog app with its own version (`recipes/chrome.rhai:61`, `:76`). The builder freezes package groups and `system` or `library` recipes only (`distro/builder/src/update_release.rs:239-243`), and Chrome is neither, so it updates between releases while the default browser cannot. *Confirmed-by-code.*
- **Inferred:** Fedora's newer Firefox build will usually run on a slightly older base from the same Fedora branch. The pins would have to check this.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| Freeze linked groups; let named stand-alone apps update from a signed list between releases | A signed list (the catalog index is unsigned today, Ember audit P-01), a library check, and a rule for which apps qualify | One single tested set |
| Ship Mozilla's own Firefox build through a catalog recipe | A recipe like Chrome's; menu, policy and codec checks | Fedora's build and its system integration |
| Release more often | No new code; hours of machine time and the owner's key each time | The owner's time; still waits on a person |
| Turn Firefox's own updater on | Almost none | Recipe as the one owner of updates; does not work on a locked root |
| Do nothing | None | Weeks between a routine browser fix and the user |

Pick: **freeze only what is linked**, because it keeps the real need and gives the browser back what Recipe promises.

### What disappears, and what stays
- **Stays:** signed releases, the frozen base, libraries, Plasma, drivers, login screen and audio, and out-of-band releases.
- **Disappears:** the refusal for stand-alone apps, and releases made only to deliver a browser fix.

### Next step
- **Do first:** sort the shipped groups into "linked" and "stand-alone" on paper, starting with Firefox, by the libraries each needs from outside its own group.
- **Right either way:** sign the catalog index. It guards the programs people install themselves today.
- **This audit is wrong if:** Fedora's Firefox updates regularly need newer shared libraries than the last release holds. Then the browser really is linked, and Mozilla's own build is the better route.

### Harm happening now
- Between releases, installed systems keep a browser with known, already fixed flaws, by policy (`docs/support-policy.md:22-24`). How far the current release is behind today was not measured.

### What changed since the last audit
None: first independent audit. The baseline does not raise this.

## LevitateOS: Fedora packages placed as plain files, their setup done by us

- **Verdict:** Good idea
- **In one sentence:** Recipe must place the same Fedora packages on an installed system that has no package manager, so doing their setup ourselves is needed whatever the image build does; what is missing is a check that no package's setup was forgotten.
- **Decision:** Open
- **Audited:** 2026-12-21, at `62a3ccf0`
- **Covers:** the base image and the package groups Recipe installs on LevitateOS. AcornOS works the same way with its own packages and is mentioned once.
- **Read:** the package-effects and root-effects recipes, the lock generator, Recipe's package reader, two group recipes, and the install scripts of all 1,056 locked base and desktop packages, read from the local package cache with `rpm -qp`. No image was built.

### The real problem
The system needs thousands of ready-made programs it cannot write itself, set up correctly both at first install and whenever software is added later.

### The root idea
To use Fedora's programs without Fedora's package manager, the system unpacks the packages as plain files and performs the setup their scripts would have done itself.

### Trace
1. `rpm-effects.rhai` (516 lines) → the base packages' scripts never run (`distro/builder/os-recipes/rpm-effects.rhai:1-6`). *Consequence.*
2. `root-effects.rhai` (282 lines) → rebuilds shared caches after *every* system change on an installed computer, for the same reason (`distro/builder/os-recipes/root-effects.rhai:3-12`). *Consequence.*
3. Accounts and service setup inside the group recipes → packages Recipe installs later do not run scripts either (`recipes/network.rhai:15-17`, `:53-57`). *Consequence.*
4. Scripts never run → no `dnf` or `apk` workflow on the installed system; Recipe is the only package manager (`README.md:57-59`, `docs/product-handoff.md:129`). *Choice* that is the given premise.

Steps 2 and 3 are the second reason. Running `dnf` during the image build would remove part of step 1 and none of steps 2 and 3.

Kinds considered:
- *Built instead of bought*: fits on its face, since `rpm` can run these scripts. Weakened by the installed side, where it is not available.
- *Wrong mechanism*: nearly fits; copying behaviour by hand invites omissions.

Rejected as the root: **not running `dnf` in the image build**, the strongest candidate. If it were reversed, 89 script-carrying desktop packages would still need our own setup on the user's computer, so it is a part and not the root.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| Base effects | Set up the base | 27 of 197 base packages carry an install script or trigger (measured) | Yes |
| Group effects and root effects | Set up software installed later | 89 of 859 desktop packages carry one (measured) | Yes |
| Our own policy in the same file: SSH settings, login lockout, audit rules | Security choices | Not Fedora's defaults; see below | Yes, wherever it lives |
| "The script changed" checks for the CA and audit tools | Stop when upstream changes | `rpm-effects.rhai:289-296`, `:339-345` | Yes |
| A check that every script was considered | Catch omissions | None found in the builder or the lock generator | Missing |

### Why it holds up, or doesn't
- **Best case:** One way to install a package at build time and on the user's computer; no package database to disagree with Recipe's receipts; builds that do not depend on scripts written for a running system. Fedora's audit script, for example, tries to start its service.
- **Confirmed:**
  - The burden is limited: 116 of 1,056 packages have any install script or trigger, and some of those do nothing useful in an image. *Confirmed-by-artifact.*
  - Fedora's scripts would not give what we ship. Its audit package installs a rule set that turns call auditing off; ours are written by hand (`distro/builder/os-recipes/audit-rules.rhai:6-11`). Its default login profile has no lockout; ours adds it (`rpm-effects.rhai:136-145`). *Confirmed-by-artifact.*
  - Package signatures are checked when the lock is made (`xtask/src/tasks/base.rs:627`, `:1155-1183`). *Confirmed-by-code.*
  - Omissions have hurt: missing CA certificates stopped every Recipe download (`docs/product-handoff.md:209`), and missing `/var/run` links stopped the audit service (`docs/website/src/releases/levitateos-1.2.json:22`). *Confirmed-by-doc.*
- **Inferred:** Most omissions are findable by listing scripts. An omission inside a script someone did read would still slip through.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| Keep it, and have the lock generator list every package with a script and refuse one nobody has marked as handled | One field per package, about 116 to sort once, then only changes | A little time at each relock |
| Run `dnf` in a throwaway build only to compare its result with ours | A build-only environment that can run scripts as root in a chroot; untested here (*needs-runtime*) | Nothing shipped; uses `dnf` as a measuring tool, which the owner's rule as written forbids |
| Run `dnf` for the base image and strip it | The same environment, plus stripping, plus our policy on top | One method becomes two: base by `dnf`, groups by Recipe |
| Use a ready-made Fedora image | Simple build | The independence the project is about |

Pick: **keep it and add the completeness list**, because it targets the actual failure, silence, and serves both places packages are installed.

### What disappears, and what stays
Everything stays. Under this verdict no machine is unneeded.

### Next step
- **Do first:** make the lock generator print the packages that carry scripts or triggers, and compare that list by hand with the effects we have.
- **Right either way:** verify signatures again where Recipe installs packages (Ember audit P-03); today only the SHA-256 pin is checked there.
- **This audit is wrong if:** sorting the 116 shows most need new hand-written code, or a comparison build shows many differences that reading the scripts did not predict.

### Harm happening now
- No current missing effect was found, but the 116 scripts were counted, not each compared with our code.

### What changed since the last audit
None: first independent audit. The baseline reaches the opposite verdict; the review explains why.

## Skipped candidates

- **Mutable installs beside A/B:** a strong candidate, left out only because of the limit of three. The review gives it a verdict of its own.
- **The marked AI with root:** nothing is built and it rests on untested facts. Judged in the review.
- **Four operating systems from one repository:** the products are given, so this is the project's purpose.
- **Our own kernel, login screen and prebuilt parts:** feature-size choices. Reversing any one removes one part.
- **Ginux as the sandbox:** an outside project. Its limits are recorded elsewhere, and it does not decide the shape of LevitateOS.
- **Already reversed, not findings:** the AI built into the apps (`docs/product-handoff.md` §3), recab's old sealed lifecycle (§2.2, §5.7), the desktop burned into the image (§2.4), and the chat question as consent. Of the last, the code still stands in `tools/recmcp`.
