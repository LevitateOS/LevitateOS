# Guest session: polkit order and default off

Findings covered: LEV-02 (high), ACO-08 (high), LEV-10 (medium), OS-25 (medium).

Design only. Nothing here was built, booted or run. Every "works" below is a claim to be proven by the scenarios in "Verification".

## Problem (what is true today)

### The guest's polkit rule is read after rules that say yes (LEV-02, ACO-08)

- polkit runs `addRule` functions in the lexical order of the rule files' base names, across all its rule folders. The first function that returns a result decides. polkit 127 (the LevitateOS lock, `polkit-127-5.fc45`) reads four folders: `/etc/polkit-1/rules.d`, `/run/polkit-1/rules.d`, `/usr/local/share/polkit-1/rules.d` and `/usr/share/polkit-1/rules.d` (the paths are in the built `polkitd` binary in `.artifacts/store`). AcornOS's Alpine `polkitd` reads the same four folders in the same order (strings of `.artifacts/parts/acorn/system/8e3c2eae…/rootfs-source/usr/lib/polkit-1/polkitd`). The audit names only two of them. A guard must look at all four, on both OSes.
- The guest's rule is an allow list. For the user `guest` it returns YES for 25 actions while the session is local and active, and NO for every other action (`tools/reclogin/dist/guest/50-reclogin-guest.rules:21-73`). It never returns "undefined" for the guest. So if it ran first, no other rule could matter for the guest.
- It does not run first. It is installed as `usr/share/polkit-1/rules.d/50-reclogin-guest.rules` (`recipes/login-screen.rhai:116`; image builder path `distro/builder/os-recipes/reclogin.rhai:144`; source list `distro/builder/src/login_screen.rs:68`).
- These sort before it and return YES for any active local subject, the guest included:
  - LevitateOS: `50-levitateos-desktop.rules` (`recipes/plasma.rhai:153`, body `recipes/look.rhai:201-208`) for `org.freedesktop.timedate1.set-timezone` and `org.freedesktop.NetworkManager.settings.modify.system`; `50-levitateos-plasma.rules` (`recipes/plasma.rhai:156-157`) for `org.kde.kcontrol.kcmclock.save`.
  - AcornOS: `50-acornos-desktop.rules` (`recipes/lxqt.rhai:117`, the same body).
  - `l` and `a` sort before `r`, so both desktop files run before the guest's.
- The audit's reading is correct. Three additions:
  - **"10-" is not early enough on AcornOS.** Alpine's NetworkManager package ships `01-org.freedesktop.NetworkManager.settings.modify.system.rules` (in the AcornOS `network` group export under `.artifacts/work/acorn/.../network-*/system/usr/share/polkit-1/rules.d/`). It allows `settings.modify.system` for members of `plugdev`. The guest has no supplementary groups (`docs/reclogin-guest.md:42`), so this rule does not reach the guest today. But the audit's example name `10-reclogin-guest.rules` would still sort after it. The name must start with `00-`.
  - **Other package rules are group-gated and do not reach the guest:** Fedora's `org.freedesktop.NetworkManager.rules` (wheel), systemd's `empower.rules` (empower), `11-fedora-kde-policy.rules` (wheel), `50-default.rules` (admin rule only). Nothing found today sorts before `00-r`.
  - **A/B is not safe from the network part.** The audit says saving connections fails on the read-only `/etc`. NetworkManager can also hold a system connection in memory only (`nmcli connection add ... save no`, kept under `/run/NetworkManager`). With `settings.modify.system` the guest can most likely add such a connection on A/B too: a DNS server, proxy or VPN for the whole machine until reboot, also for other users logged in at the same time. Not verified; the scenario below checks the polkit answer, which covers both cases.
- `kcmclock.save` sets the clock through KDE's helper. That needs no write to `/etc`, so it works on A/B too.
- `docs/reclogin-guest.md:72,77` (network: existing connections only; time: no) and owner decision 3 ("no new WiFi") are not enforced.

### The guest is on by default and nothing asks (LEV-10, OS-25)

- `Config::default()` sets `guest: true` (`tools/reclogin/src/config.rs:30-37`). A missing `/etc/reclogin.conf` or a file without a `guest` line gives the Guest entry.
- The shipped file says "Default: on" and has no active `guest` line (`tools/reclogin/dist/reclogin.conf:22-23`).
- The installer asks nothing. The request has `autologin` but no guest field (`tools/recstrap/src/bin/recsetup/request.rs:31-34`). The setup program writes only `autologin` and `autologin_session` into `/etc/reclogin.conf` (`distro/builder/guest/installed/system-setup.sh:77-99`). The system-setup TUI asks only the autologin question on the User page (`tools/tui/apps/install/system-setup/src/presentation/pages.tsx:668-680`; `src/domain/setup.ts:62-63`).
- This is what the owner chose on 2026-11-15: decision 2, "The Guest entry is on after installation. The installer asks nothing." (`docs/reclogin-guest.md:308`). This design asks the owner to change it (**D1**).
- None of the guest code has run. The reclogin README lists stage 7 (the guest) and stage 6 (automatic login) as written and compile-checked, never run (`tools/reclogin/README.md:1027-1043`). The Login scenario checks only that reclogind and the greeter run (`testing/install-tests/test-scripts/login.sh:60-83`). So 1.0 ships a passwordless entry whose limits were never tested, and the first defect found in it (above) is a security hole.
- On A/B, an owner who wants the guest off today must edit the other root's `/etc/reclogin.conf` and reboot (`docs/content/src/content/01-getting-started/07-post-installation.ts:33`). The default matters more because changing it is hard.
- The 1.0 release notes do not mention the guest (`docs/website/src/releases/levitateos-1.0.ts`, `acornos-1.0.ts`; that part is LEV-16, another topic).

## Constraints and prior decisions

- Guest design decisions of 2026-11-15 (`docs/reclogin-guest.md:305-313`): settings in `/etc/reclogin.conf` (1), guest on and no question (2, to be changed by D1), no new Wi-Fi (3), USB mount/unmount/eject only (4), automatic login may go to the guest (7).
- Gates always have an override, and their text gives the fact and the way forward.
- No backwards-compatibility layer: the rule file is renamed, not kept under both names.
- 1.0 systems exist. The fix must reach them by update, and they need a mitigation until then.
- AcornOS stays musl and small: nothing here adds a dependency.
- CI is quick checks only. The proof is a local VM scenario (libvirt session domain), not CI.

## Options considered

**Polkit order**

1. **Rename the guest's rule so it sorts first (`00-reclogin-guest.rules`).** One file, both OSes, no change to the desktop recipes. Chosen.
2. **Add `subject.user != "guest"` to the desktop and plasma rules.** Rejected as the fix. It spreads reclogin's account name into every desktop recipe, and any package rule that says YES to "active local" still wins. Every new desktop recipe would have to remember it.
3. **Gate the desktop rules on a group the installer gives people** (for example `netdev`). Rejected. It changes who may do what for ordinary users (a user made later without the group loses the right), and it still leaves the guest depending on every other file's wording.
4. **Rely on the rename alone.** Rejected. A later package update or a group a user installs can add a file that sorts first. A cheap check that fails closed is worth having (option 1 plus a guard, see Design).

**Default**

1. **Off, and the installer asks one yes/no question, default no.** Chosen (D1).
2. **Off, the installer asks nothing.** Simpler, but the guest becomes a hidden feature that on A/B can only be turned on by editing the other root. Second choice.
3. **On, as today, with the polkit fix and a release-notes line.** Rejected. It ships an untested passwordless entry on every machine.
4. **Write `guest = off` into `dist/reclogin.conf` and keep the code default on.** Rejected. Two sources of truth; a file without the line would still turn the guest on.

## Design

### 1. The guest's polkit rule runs first

- Rename `tools/reclogin/dist/guest/50-reclogin-guest.rules` to `00-reclogin-guest.rules`. It is installed as `/usr/share/polkit-1/rules.d/00-reclogin-guest.rules` on both OSes. The allow list does not change. Only the first comment line changes: it names the new path and says the name must sort first (today it names the `50-` path, `50-reclogin-guest.rules:1`).
- Nothing else changes in polkit: the desktop rules keep granting their actions to ordinary users at the machine.

### 2. reclogind checks the order before it offers the guest

The same check runs at two points:

- at start, in `guest::at_start` (`tools/reclogin/src/bin/reclogind/guest.rs:388-404`, called once from `main.rs:238`), so the screen does not offer Guest;
- again in `guest::worker_login` (`guest.rs:2389`), before the `reclogin-guest` PAM service opens. Both the Guest entry (`login.rs:635-650`) and `autologin = guest` (`autologin.rs:176-185`) reach a guest session only through it (`worker.rs:456`). So a rule added after reclogind started is caught at the next guest login, not only at the next boot.

Each time, reclogind (root) reads the base names in the four polkit rule folders, in polkit's order: sorted by base name; for a name in more than one folder, the first folder in the list above wins.

- If the first name is `00-reclogin-guest.rules` and the file that wins for that name is the shipped one (that path itself, or a file with the same bytes), the check passes.
- Otherwise the Guest entry is `Unavailable` (the existing state; the greeter already shows Guest as not offered), and a guest login in `worker_login` is refused with the screen's existing "not offered" text. One log line gives the fact and the way forward. Two forms:

  `reclogin: Guest is off: polkit reads /usr/share/polkit-1/rules.d/00-acme.rules before the guest's rule /usr/share/polkit-1/rules.d/00-reclogin-guest.rules. This check looks at file names only, not at what the rule does, so a rule there could allow the guest more than its allow list. Rename that file so it sorts after 00-reclogin-guest.rules; or set "guest_rules_check = off" in /etc/reclogin.conf to offer the guest anyway. Then restart the login screen.`

  `reclogin: Guest is off: /etc/polkit-1/rules.d/00-reclogin-guest.rules replaces the shipped guest rule and differs from it. Remove it (the shipped rule in /usr/share/polkit-1/rules.d is the guest's limits); or set "guest_rules_check = off" in /etc/reclogin.conf to offer the guest anyway. Then restart the login screen.`

- The guard checks name order and the winning file's bytes only. It does not read what an earlier rule does. So a harmless early file (one that returns nothing for the guest) also turns the guest off, until it is renamed or the override is set. That is on purpose: reading JavaScript rules to judge them is not cheap or safe.
- The override is a new key in `/etc/reclogin.conf`: `guest_rules_check = on | off`, default `on` (**D2**).
- Each check reads four directories and at most two files (the winner and the shipped file). If a folder cannot be read for a reason other than "missing", the check fails closed with that reason in the line.
- This catches a package or a user-installed group that adds an earlier rule later, at the next guest login, without a new reclogin.
- What it cannot catch: polkit reloads rule files as soon as they change. A rule dropped in while a guest session is already running takes effect for that session at once. Only root can write those folders, so this needs root already; the guard's job is the package or group that does it by accident, and the next login catches that.

### 3. The guest is off by default

- `Config::default()` gets `guest: false`. The code is the only place the default lives.
- `dist/reclogin.conf` says `Default: off`, explains that the guest has no password and that its limits come from `/usr/share/polkit-1/rules.d/00-reclogin-guest.rules`, and documents `guest_rules_check`. It keeps no active `guest` line.
- With `guest` off, reclogind already does the right thing: no entry, the `reclogin-guest` PAM service is never opened, `autologin = guest` is refused (`guest.rs:396-398` sets the entry off; `autologin.rs:176-185` refuses; `docs/reclogin-guest.md:264`). The account stays and is locked.

### 4. The installer asks

- `recsetup` request: a new field `guest: bool` (default `false`) and a flag `--guest` ("On a desktop system, offer a guest session without a password on the login screen (off by default)"). Plan: a new `Section::Guest` step, only when `guest` is true. It refuses a target without a desktop with the same text pattern as autologin (`plan.rs:456-462`), and a target without reclogin when the default set is not being installed (`plan.rs:470-476`). The step runs `recipe-system-setup guest on`.
- Setup program: a new action `guest on|off` in `system-setup.sh`. It sets the `guest` key in `/etc/reclogin.conf` the same way the `autologin` action sets its keys (replace in place, add if missing, keep the other lines, write a temp file and rename). One small shell function shared by both actions replaces the copy of the awk code.
- system-setup TUI: on a target with a desktop only (`system.target.desktop`, the same condition as the autologin question, `presentation/use-setup.ts:354-356`), one yes/no question on the User page. It comes after the autologin answer, or right after the user is skipped. On a target without a desktop it is never asked and `guest` stays `false`, so the TUI cannot send a request recsetup would refuse.
  - Title: "Offer a guest session?"
  - Text: "With yes, the login screen shows Guest. Anyone at the machine can use the desktop without a password. Nothing they do is kept after logout. They cannot change system settings, install for everyone, add Wi-Fi networks or read other people's files."
  - Keys line: "y: offer Guest · n: no guest (the default)"
  - `Answers.guest: boolean` (default `false`), `Request.guest`, and `--guest` in `requestArgs` (`src/app/runner.ts:51-58`). The review card lists it when yes.
- Also asked when no user is created? Yes, on a desktop target: the question is independent of the user. It is on the User page because that page already holds the login-screen question.
- Automatic login to the guest stays an `/etc/reclogin.conf` edit for administrators (decision 7 allows it; the installer does not offer it, to keep the questions few).

### Failure behaviour

| Case | What happens |
| --- | --- |
| A rule file sorts before the guest's | Guest not offered; log line as above; override key |
| `/etc/reclogin.conf` missing or without `guest` | Guest off |
| `guest = on` but the account is wrong | Existing behaviour: `Unavailable`, log line (`guest.rs:389-395`) |
| `autologin = guest` with the guest off or the check failing | Existing behaviour: refused (`autologin.rs:176-185`), login screen with one line saying so |
| A rule is added while reclogind runs | The next guest login is refused in `worker_login` with the log line; a session already running is not ended |
| `/etc/polkit-1/rules.d/00-reclogin-guest.rules` exists (the 1.0 mitigation below) | It replaces the shipped rule. Same bytes: passes. Different bytes (the 1.0 copy names the `50-` path): Guest off, second log line, remove it or override |
| Admin edited the shipped `/usr/share/polkit-1/rules.d/50-reclogin-guest.rules` on a mutable 1.0 install | The update that renames it is refused as a whole: Recipe refuses to remove a changed owned file outside `etc/` and names the path (`tools/recipe/src/system.rs:686-688`, `:724-731`). Way forward: restore the file (or delete it), then update again. The security notice says never edit the shipped rule; use a file in `/etc/polkit-1/rules.d` instead. On A/B, `/usr` is read-only in the booted root, so this only happens if someone edited it in `/run/recab/other` |

## Changes by component

| File / module | Change |
| --- | --- |
| `tools/reclogin/dist/guest/50-reclogin-guest.rules` | Renamed to `00-reclogin-guest.rules`; first comment line names the new path and why it must sort first |
| `tools/reclogin/src/config.rs` | `guest` default `false`; new key `guest_rules_check` (bool, default `true`); module doc updated |
| `tools/reclogin/src/bin/reclogind/guest.rs` | Rule-order check in `at_start` (result folded into `Setting::Unavailable`) and again in `worker_login` before PAM opens; its own log lines |
| `tools/reclogin/dist/reclogin.conf` | "Default: off"; new key documented |
| `tools/reclogin/README.md` | File table (`:667`), settings table (`:33`), stage notes |
| `distro/builder/os-recipes/reclogin.rhai:144`, `distro/builder/src/login_screen.rs:68` | New file name |
| `recipes/login-screen.rhai:116` and `SOURCES` | New file name; new prebuilt keys for both C libraries (`prebuilt publish login-screen levitate` and `acorn`), sources moved by hand as the recipe's comment says |
| `tools/recstrap/src/bin/recsetup/request.rs`, `plan.rs` | `guest` field, `--guest` flag, `Section::Guest` step |
| `distro/builder/guest/installed/system-setup.sh` | `guest on|off` action; shared key-setting function with `autologin` |
| `tools/tui/apps/install/system-setup/src/domain/setup.ts`, `app/runner.ts`, `presentation/pages.tsx`, `presentation/cards.tsx`, `fixtures/recsetup` | The guest question, answer, request field and flag |
| `docs/reclogin-guest.md` | Rule name and reason for `00-`; decision 2 marked as replaced by D1 with the date; the "Administrator setting" section says default off |
| `testing/install-tests` | New scenario `guest-session`; two lines in `test-installed-boot.sh` (below) |

The desktop rules (`recipes/look.rhai:201-208`, `recipes/plasma.rhai:156-157`) do not change.

## Installed 1.0 systems

**Through the next release.** `login-screen` is in the default set of both OSes (`distro/variants/levitate/distro.toml:208`, `distro/variants/acorn/distro.toml:180`). The next release (LevitateOS 1.1, AcornOS serial 2) carries the new group. When Recipe applies it:

- `00-reclogin-guest.rules` is written and `50-reclogin-guest.rules` is removed (an owned, unchanged file under `usr/`; `tools/recipe/src/system.rs:693-735`).
- The new reclogind reads `guest` as off when the line is missing.
- `/etc/reclogin.conf`: if the owner never changed it, it is replaced by the new text. If it was changed (the installer wrote `autologin`, or the owner wrote `guest = on`), it is kept and the new text is written beside it as `reclogin.conf.recipe-new` (`system.rs:658-665`). A kept file without a `guest` line now means off.
- Result: after the update the guest is off unless the owner wrote `guest = on`. Machines that used the guest, including `autologin = guest` kiosks, lose it until the owner adds `guest = on`. The release notes must say this in one line with the command (**D3**).
- This needs the update path itself to work. On AcornOS that path has never been proven (ACO-07, OS-13); see `03-security-update-process`.
- How it gets there, per install type. Mutable: `recupdate apply` runs Recipe's `apply-release` on the running root. A/B: `recab update` fetches the release, copies the booted root to the other one, runs `recipe --system apply-release` into it and boots it once (`tools/recab/src/main.rs:47-50`, `update.rs:352-405`). That is the 1.0 recab, which the A/B install's boot step put on the system from the live medium (`distro/builder/src/pipeline/live_tools.rs:35-47`). recab is not in `base.tar.zst`, so the release does not update recab itself. This fix needs no recab change: `login-screen` is a release group (`recipes.tar.zst`), and the 1.0 recab already applies release groups. A/B 1.0 systems therefore get it with the recab they have, with that recab's known flaws (LEV-08: run `recab update` only after booting any pending edit; OS-26).

**Before that release: a mitigation users can apply now.** 1.0's reclogind already honours `guest = off` (`config.rs` parse; `guest.rs:396-398`). With the guest off, no guest session can start, so the polkit order cannot be used. Publish this as a security notice on both release pages and in the advisory channel of `03-security-update-process`:

- Mutable install, as root: add `guest = off` to `/etc/reclogin.conf` and restart the login screen (`systemctl restart reclogin` or `rc-service reclogin restart`), or reboot.
- A/B install, as root: add `guest = off` to `/run/recab/other/etc/reclogin.conf`, run `recab boot-other`, reboot. Because the booted root then holds the line, a later `recab copy` or `recab update` carries it (LEV-08 does not wipe it; it is in the root being copied).
- Owners who want to keep the guest on 1.0 can instead copy the shipped rule to `/etc/polkit-1/rules.d/00-reclogin-guest.rules`:
  - Mutable, as root: `cp /usr/share/polkit-1/rules.d/50-reclogin-guest.rules /etc/polkit-1/rules.d/00-reclogin-guest.rules`. polkit picks it up at once.
  - A/B, as root: copy it to `/run/recab/other/etc/polkit-1/rules.d/00-reclogin-guest.rules` (make the folder if missing), `recab boot-other`, reboot.
  - It sorts before every desktop rule (`00-r` < `50-…`), so the guest's allow list decides.
  - After the update, the guard sees this `/etc` file replace the shipped `00-reclogin-guest.rules` with different bytes (its first comment line still names the `50-` path) and turns the guest off with the second log line above. The fix is to delete the `/etc` copy, since the update ships the same rule. The release notes line (D3) says so. This is a visible, fail-closed step, not a silent loss.
- Never edit the shipped `/usr/share/polkit-1/rules.d/50-reclogin-guest.rules`. On a mutable install an edited owned file makes the next update refuse (see the failure table). Put any local change in `/etc/polkit-1/rules.d`.

No reinstall is needed.

## Verification

All local; none of it is a CI job.

1. **Every install scenario** (`test-installed-boot.sh`), two new checks:
   - "The guest is off by default": `/etc/reclogin.conf` has no `guest = on` line, and reclogind's log has "the Guest entry is switched off".
   - "The guest's polkit rule is read first": the first base name across the four rule folders, sorted, is `00-reclogin-guest.rules`.
2. **New scenario `guest-session`** (both OSes; mutable install first, A/B once `01-per-machine-state` makes `/etc/reclogin.conf` writable at run time):
   - Write `guest = on` and `autologin = guest` to `/etc/reclogin.conf` over the serial root shell, reboot.
   - A guest session is listed by logind/elogind as active and local; `/run/reclogin/guest` is a tmpfs, mode 0700, owner 60600.
   - Take the guest session leader's pid and run `pkcheck --action-id <id> --process <pid>` as root:
     - must be refused: `org.freedesktop.NetworkManager.settings.modify.system`, `org.freedesktop.timedate1.set-timezone`, `org.freedesktop.timedate1.set-time`, `org.freedesktop.login1.set-user-linger`, `org.levitateos.recipe.change`, and on LevitateOS `org.kde.kcontrol.kcmclock.save`;
     - must be allowed: `org.freedesktop.NetworkManager.network-control`, `org.freedesktop.udisks2.filesystem-mount`.
   - Drop a test file `/etc/polkit-1/rules.d/00-aaa.rules` (a rule that returns nothing), restart reclogin: the log has "Guest is off: polkit reads ...", and no guest session starts. Set `guest_rules_check = off`, restart: the guest is offered again. Set it back to `on`.
   - Login-path check: with reclogin running and the guest offered, drop `00-aaa.rules` again without a restart, then ask for a guest login without restarting reclogind, through the greeter's socket (the scenario adds a small client step for this if the Login scenario has none): it is refused and the log has the line. Remove the file.
   - Shadow check: copy a changed rule to `/etc/polkit-1/rules.d/00-reclogin-guest.rules`, restart: the second log line, no guest. Remove it.
   - Fail-before: run the polkit part of this scenario once against a 1.0 image (old name, guest on): `settings.modify.system` and `set-timezone` must come back allowed there. That proves the scenario sees LEV-02/ACO-08 before it proves the fix.
   - End the guest: `loginctl terminate-user guest`. Then no process with uid 60600, `/run/reclogin/guest` is gone, the cleanup log line is there.
   - This is the first run of reclogin stages 6 and 7 (OS-25, "guest stages never run"). Failures there are bugs in the guest code and are recorded in `docs/v1.0.0-issues.md`.
3. **Installer**: the system-setup TUI story with the fixture `recsetup` shows the question, and `--guest` reaches the request. One install run with `--guest` checks that `/etc/reclogin.conf` has `guest = on` and the other lines kept.
4. **Update**: in the update scenario of `03-security-update-process`, start from a 1.0 install, apply the new release, check that `50-reclogin-guest.rules` is gone, `00-reclogin-guest.rules` is present, and the guest is off. Two variants on the mutable install: with the 1.0 mitigation copy in `/etc/polkit-1/rules.d` and `guest = on`, the guest is off with the second log line until the copy is removed; with the shipped `50-` rule edited, the update is refused and the refusal names the path.

## Owner decisions

- **D1. Default and question.** Replace decision 2 of 2026-11-15 ("on, the installer asks nothing"). Recommended: **off by default, and the installer asks one yes/no question on the User page, default no.** Reason: the guest has never run, its first defect was a security hole, and on A/B turning it off later means editing the other root. Second choice: off and no question.
- **D2. The rule-order guard in reclogind, with `guest_rules_check = off` as its override.** Recommended: **yes.** It costs four directory reads at start and at each guest login, and stops a later package rule from silently widening the guest. It checks names only, so a harmless early rule also needs a rename or the override.
- **D3. Guest off after the update on 1.0 machines that never wrote `guest = on`.** Recommended: **yes**, with one line in the release notes ("The guest session is now off unless `/etc/reclogin.conf` says `guest = on`. If you copied the guest rule to `/etc/polkit-1/rules.d/00-reclogin-guest.rules`, delete that copy.") and the security notice above published now.

## Dependencies and size

- Needs: `03-security-update-process` (advisory channel, the update scenario that proves 1.0 systems take it). The release-notes line goes with the public-claims work (LEV-16).
- Helped by: `01-per-machine-state`. Until it lands, turning the guest on or off on A/B still means the other root and a reboot; the `guest-session` scenario runs on mutable installs only.
- Unblocks: the first real run of reclogin's guest and automatic login stages, and the "Docs that claim more than was done" cleanup for `docs/reclogin-guest.md`.
- Size: **M.** The polkit rename and the default are S. The reclogind guard, the installer question across recsetup, the setup program and the TUI, two prebuilt publishes and the new scenario make it M.

## Review response

- (minor) An edited leftover `50-reclogin-guest.rules` is not harmless; Recipe refuses the update. **Accepted.** The failure table now says the update is refused and names the path (`tools/recipe/src/system.rs:686-688`, `:724-731`), with the way forward. The security notice says never edit the shipped rule.
- (minor) The keep-the-guest mitigation `00-guest-first.rules` clashes with the guard, and has no A/B path. **Accepted in part.** The copy is now named `/etc/polkit-1/rules.d/00-reclogin-guest.rules`, with a mutable and an A/B command. Declined: keeping the rule's bytes the same through the rename. Its first line names the `50-` path (`50-reclogin-guest.rules:1`), and a wrong path in a security file misleads. Instead the guard names the `/etc` copy in its own log line, the guest stays off (fail closed), and the release notes say to delete the copy.
- (minor) The guard runs only at reclogind's start, but polkit reloads rules at once. **Accepted.** The check also runs in `guest::worker_login` before PAM opens, the one path the Guest entry and `autologin = guest` share (`worker.rs:456`). The design states what it still cannot catch: a rule added during a running guest session, which needs root.
- (minor) The guard checks name order only; the folder list was taken from the LevitateOS polkit only. **Accepted.** The design and the log line say the guard looks at names and bytes, not at what a rule does. The AcornOS `polkitd` was checked: it reads the same four folders in the same order.
- (minor) The TUI question must be skipped on targets without a desktop. **Accepted.** It is asked only when `system.target.desktop`, the autologin condition (`use-setup.ts:354-356`).
- (minor) Wrong citation for the `autologin = guest` refusal. **Accepted.** Now cites `autologin.rs:176-185`.
- Brief fact, recab outside `base.tar.zst`. **Added.** The fix needs no recab change; A/B 1.0 systems get it through the 1.0 recab's `recab update`, which applies release groups.
- Brief fact, no unit tests. **Kept.** All checks are install-scenario steps, including a fail-before run against a 1.0 image.
