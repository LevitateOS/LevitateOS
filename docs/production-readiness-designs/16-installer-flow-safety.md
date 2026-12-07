# Installer flow safety: root B, the boot step, interrupted steps, the disk list

Findings covered: OS-03 (high), OS-07 (high), OS-21 (medium), OS-33 (low).

Design only. Nothing here was built, booted or run. Line numbers are from the
checkouts on 2026-12-07 (recstrap `6d57124`, recab `128d5b7`).

## Problem

### OS-03: the A/B boot step will format or empty any partition given as root B

The path a root B device takes today:

1. `recsetup plan` checks that `--slot-b` is a block device, differs from
   `--slot-a`, and is not the partition mounted at `--root`
   (`tools/recstrap/src/bin/recsetup/plan.rs:606-623`, `block_device` at
   `:826-846`). Nothing else.
2. `recab init` (`tools/recab/src/installation.rs:138-261`) checks that the two
   PARTUUIDs differ (`:140-143`), that root A is the mounted ext4 root and not
   the running system (`:150-160`), that root A, root B, `/var` and the ESP are
   four partitions (`:161-168`), that an existing record names the same roots
   (`:169-175`), and for root B only that it is a block device (`:184-187`)
   and not mounted (`:188-194`).
3. It then saves the record (`:196-200`), mounts root B as ext4, and if the
   mount fails for any reason runs `make_filesystem` (`:218-224`), which is
   `mkfs.ext4 -F -q` (`tools/recab/src/other.rs:111-121`). If the mount works,
   the sync makes root B an exact copy of root A and removes everything root A
   lacks (`tools/recab/src/sync.rs:1-4`).

So an NTFS volume, a LUKS container, a swap partition or an unformatted data
partition is reformatted (mount fails, mkfs runs). An ext4 data partition or
another distro's root is emptied (mount works, the sync deletes its files).
Nothing checks the disk, the GPT type, the size or the contents.

How a wrong device gets there: the guide prints fixed example devices
(`EXAMPLE_DISK`, `/dev/nvme0n1p3` as root B, `docs/content/src/install.ts:157-169`)
inside the command the user is told to type
(`docs/content/src/content/01-getting-started/06-installation-boot.ts:71-75`,
also `08-troubleshooting.ts:72`). On a machine with Windows on `nvme0n1`
and LevitateOS on a second disk, a copied example erases `nvme0n1p3`.

The audit's reading is correct. Two additions: `recab init` does check more
than "unmounted block device" for the other partitions (list above), and the
record is saved before the copy, which matters for the retry rule below.

### OS-07: the boot step has no app

- The live ISO's install screen offers three apps: `disk-plan`, `base-system`,
  `system-setup` (`distro/contract/src/install_ux.rs:28`).
- `system-setup` never passes `--boot`, `--slot-a`, `--slot-b` or
  `--root-device` (`tools/tui/apps/install/system-setup/src/app/runner.ts:48-59`).
  Its Done page says the system is "not bootable yet" and sends the user to
  the guide's Boot step (`presentation/pages.tsx:928`, `:941`;
  `presentation/setup-screen.tsx:297`).
- The guide step is a typed `recsetup apply ... --boot ab --slot-a ... --slot-b ...
  --machine-id && recab verify-installation` command (`install.ts:232-233`)
  built from the example disk.
- The devices the user needs are already on the machine: `disk-plan` records
  `slot_a`, `slot_b` and `root_device` in `/run/install/state.json`
  (`tools/tui/kit/install-state/src/index.ts:23`, `:52-61`). A helper that
  turns that record into the boot arguments already exists, `bootArgs`
  (`install.ts:185-193`), but only the static guide uses it, with the example
  disk.

The audit's correction stands: there is a warning, but nothing fills in the
devices.

### OS-21: an interrupted configuration step refuses any changed answer

- `recsetup apply` keeps progress in `<root>/var/lib/recsetup/apply.json`:
  the request and the commands of the steps that finished
  (`tools/recstrap/src/bin/recsetup/progress.rs:15-22`, `:89`).
- When the file holds an unfinished request with at least one finished step
  and the new request differs (boot device paths aside, `:33-40`), apply
  refuses: "an unfinished personalization request must be resumed before
  changing its settings" (`:122-124`). The fix text for every refusal in this
  file is the same: "resume the original installation request on its original
  target; do not reset an installed system" (`:28-30`). It does not say what
  the original request was, where the file is, or what else the user can do.
- The refusal also hits the boot step. The boot command is a separate request
  (`--boot ... --machine-id`). If the configuration request was interrupted,
  the boot command is refused with the same text.
- Steps are already matched by their exact command (`progress.rs:150-158`): a
  new request re-runs every step whose command changed and skips the
  identical ones. Time zone, locale, keymap and hostname are overwrites. The
  software step skips itself when its recipes are installed (`plan.rs:189-197`).
- Three steps are not safe to skip or drop that way:
  - **Passwords.** The step's command is always `recchroot <root> -- chpasswd`;
    the secret comes from stdin and is never stored (`plan.rs:436-453`,
    `progress.rs:1`). A corrected password has the same command, so it would
    be skipped as "identical" and the old password would stay.
  - **Autologin.** The step exists only when `--autologin` is given
    (`plan.rs:456-484`); nothing turns it off. Dropping `--autologin` from a
    new request leaves `/etc/reclogin.conf` logging the user in
    (`distro/builder/guest/installed/system-setup.sh:77-98`).
  - **Users and the root password.** An existing user "is left as it is"
    (`plan.rs:419-425`), so a user the earlier attempt created keeps its
    groups, shell and admin rights even when the new request changes them. A
    root password the earlier attempt set stays when the new request drops
    `--root-password` (`plan.rs:349-351`). A user the new request no longer
    names stays too.
- The real boundary is `recab init`: after it, `installation.json` exists and
  root B is a copy of root A. A *different* request is then refused
  (`progress.rs:125-132`) and must stay refused. The *same* request still
  resumes (`:118-121`, checked before the refusal), and `recab init` is never
  counted as done (`:150-156`), because init saves the record before the copy
  (`installation.rs:196-200`) and its own error asks for "the same recab init
  again" (`:255-260`). That retry must keep working.

### OS-33: `recpart list-disks` offers loop devices

- `LsblkDisk::is_whole_disk` accepts type `disk` and `loop`
  (`tools/recpart/src/preflight.rs:60-63`). `list_disk_inventory` drops only
  zram (`:445-457`). On the live system the EROFS rootfs image (and any other
  image file attached the same way) is a loop device, so it is listed as an
  install target, and `disk-plan` shows them
  (`tools/tui/apps/install/disk-plan/src/app/plan-runner.ts:15`, `:100-107`).
- The install scenario already works around it by skipping `/dev/loop*`
  (`testing/install-tests/src/scenarios/install.rs:50-54`).
- The installer medium itself, when it is a USB stick, is type `disk` and is
  listed with no mark. `recpart apply` would refuse it because
  `/run/live-media` is mounted on it (`ensure_disk_not_mounted`,
  `preflight.rs:237-263`), but only after the user picked it.
- `loop` must stay allowed for `apply` and `inspect`: `tools/recpart/tests/loop_disk.rs`
  installs onto a loop device.

## Constraints and prior decisions

- Text gives the fact and the way forward; every gate has an override.
- Recab: nothing old stays. The mkfs-on-mount-failure branch is removed, not
  kept behind a flag.
- No version switches for unreleased formats. The `list-disks` schema and the
  install state file change in place with a version bump; their only readers
  are in this repo and ship on the same medium.
- No AI calls. The apps run `recsetup` and `recab`, nothing else.
- recab's contract stays small (`tools/recab/CLAUDE.md`): the new check lives
  in `recab init` only, which already owns root B at install time.
- CI is quick checks; the VM scenarios run locally under libvirt session
  domains.
- AcornOS: nothing here adds a package. `blkid` (util-linux) and `lsblk` are
  already used by recab and recpart on both distros.

## Options considered

OS-03:

1. **Require the `ROOT_B` label** (audit's suggestion). Rejected as a hard
   rule: manual layouts may set their own label (`tools/recpart/src/manual.rs:285`,
   `:510`), and a label is easy to share by accident (another LevitateOS disk).
   Kept as information in the message.
2. **Have recab read `/run/install/state.json`.** Rejected: recab runs without
   the apps (typed installs, tests), and a TUI file must not become recab
   input. The apps use the file; recab checks the disk itself.
3. **Ask for a typed confirmation every time.** Rejected: the normal case
   (the empty partition recpart just made) needs no question, and a question
   asked every time gets answered without reading.
4. **Check what root B is and what it holds, refuse anything that is not
   an empty slot of this install, with a PARTUUID-named override.** Chosen.

OS-07:

1. **Add a Boot page to `system-setup`.** Possible, but that app would then
   own two recorded steps, two `recsetup` requests and two resume paths, and
   a user who configured by hand would have to open the configuration app to
   install the boot loader. Kept as the alternative in D1.
2. **Fold `--boot` into the configuration request.** Rejected: the guide's
   service choices come between the two, and a failed copy would mark the
   whole configuration as unfinished (OS-21 again).
3. **A fourth app, `boot-setup`, one recorded step.** Chosen, in two phases.
4. **Only fill the command in.** `system-setup`'s Done page prints the boot
   command built by the existing `bootArgs` helper from the `disk` record.
   Cheap, and it removes the copied-example risk on its own. Chosen as
   phase 1 of option 3, not as the whole answer: it still asks the user to
   type a long command and to do the Services review by hand.

OS-21:

1. **Keep the refusal, improve the message.** Rejected: the user still cannot
   change a wrong answer without editing a file under `/var/lib`.
2. **An explicit `--replace` flag.** Rejected as the default: for time zone,
   locale, keymap, hostname and the software step, replacing is safe, so a
   flag would be a gate with no danger behind it.
3. **Replace by default before `recab init`; always re-run the passwords
   step; refuse (with an override) when the earlier attempt left autologin,
   a root password or a user the new request drops or changes; refuse a boot
   request while a configuration request is unfinished; add `--restart`.**
   Chosen.

OS-33:

1. **Hide the installer medium.** Rejected: a user looking for "my USB stick"
   should see it and be told why it cannot be used.
2. **Hide loops, mark the medium, `--all` shows everything.** Chosen.

## Design

### 1. Root B check in `recab init` (OS-03)

`recab init --mode ab` runs one new check, `slot_b::check`, after the existing
mount and partition checks (`installation.rs:184-194`) and before the record
is saved (`:196`). It answers one question: is this partition root B of this
install? It reads only.

Structural facts, all required:

| Fact | How it is read | Why |
|---|---|---|
| Same disk as root A | `/sys/class/block/<b>` and `/sys/class/block/<a>` both have a `partition` file and the same parent directory | recpart puts both slots on the one disk it partitions |
| GPT type is Linux filesystem | `blkid -p -o value -s PART_ENTRY_TYPE`, compared with `recpart::policy::LINUX_TYPE` ignoring case (blkid prints lowercase, the constant is uppercase, `policy.rs:20`) | NTFS/BitLocker/ESP/swap/MS reserved partitions have other types |
| Same size as root A | `/sys/class/block/<x>/size` | both the template and manual layouts give the slots equal sizes (`manual.rs:728-737`) |

Content, one of these:

| Content (`blkid -p -o export`, then a read-only mount when ext4) | Result |
|---|---|
| The record on `/var` already names this PARTUUID as root B | accepted (a retried init; the record is saved before the copy, `:196`) |
| No signature at all (blkid exit 2) | accepted, filesystem created |
| ext4 whose top level holds only an empty `lost+found` | accepted (the fresh filesystem recpart made) |
| ext4 with a slot marker (`recinit::installed::IMMUTABLE_CONFIG`, `tools/recinit/src/installed.rs:6`) naming slot B and `PARTUUID=<root A>` as its other root | accepted (an earlier copy of this same install) |
| Anything else: another filesystem type, LUKS, swap, BitLocker, a populated ext4, an ext4 that does not mount | refused |

The content probe mounts ext4 read-only at `/run/recab/check-b` (`ro,nosuid,nodev,noexec,noload`)
and unmounts it before returning.

After an accepted check, `init` mounts root B read-write. If that mount fails,
`mkfs.ext4` runs only when the check found "no signature" or "empty ext4". In
every other case a failed mount is an error, never a reformat. The current
unconditional fallback (`installation.rs:218-224`) is removed.

Refusal text names what is there and the way forward, for example:

```
recab: refused: '/dev/nvme0n1p3' (PARTUUID 6f1c…, 120.0 GiB) is not root B of this install:
  it is on /dev/nvme0n1, root A is on /dev/sda
  its GPT type is Microsoft basic data, not Linux filesystem
  it holds an ntfs filesystem labelled 'Data'
Root B is the empty partition recpart made next to root A; `recpart apply` and
disk-plan report it (on /dev/sda: /dev/sda3, label ROOT_B, 20.0 GiB, empty).
To erase this partition anyway and use it as root B, pass
  --slot-b-erase 6f1c…
```

The "on /dev/sda" hint lists the partitions on root A's disk that pass the
structural checks, so the right device is in the message.

Override: `--slot-b-erase <PARTUUID>` on `recab init` and on `recsetup apply`
(passed through). It must equal root B's PARTUUID exactly; a mismatch is its
own refusal. With it, the content and structural checks are skipped and a
failed mount reformats. It does not skip the existing checks (block device,
not mounted, not root A, not `/var`, not the ESP). The PARTUUID is a long
string the user has to read off the message, so it cannot be a copied example.

`recsetup plan` runs the structural part early, through a shared function in
recpart (below), so the plan and the apps show the refusal before anything
runs. `recab init` stays the authority: it runs the full check every time.

Not changed: `recab copy` and `recab update` re-create the other root when it
cannot be read (`tools/recab/src/ab.rs:182-191`). There the partition comes
from the recorded PARTUUIDs of an installed system, not from typed input.
Topic 01 (RAB-13) owns that path.

### 2. The `boot-setup` app (OS-07)

**Phase 1 (small, first).** `system-setup`'s Done page reads the `disk`
record and prints the filled-in boot command, built by `bootArgs`
(`install.ts:185-193`) from the recorded `slot_a`, `slot_b` or `root_device`.
With no `disk` record it prints the placeholder command and "use the
devices `recpart apply` reported". This alone ends the copied-example path.
It ships with the root B check (section 1) and the guide placeholders.

**Phase 2 (the app).** A fourth install app, `boot-setup`, in `tools/tui/apps/install/boot-setup`,
built on the same kit as the other three. It types no device.

Input: `/run/install/state.json` (or `INSTALL_STATE`). It needs the `disk`
record. It warns, and goes on, when `base` or `setup` are missing (a user who
did those steps by hand). Without a `disk` record it stops: "No disk step is
recorded in /run/install/state.json. Run disk-plan, or give the devices
`recpart apply` reported: boot-setup --slot-a DEV --slot-b DEV (A/B) or
--root-device DEV (mutable)." Those flags are the override for typed disk
steps.

Pages:

1. **Devices.** Mode, target, and per root the device, size, label, disk and
   content, from `recsetup plan --root T --boot ab --slot-a A --slot-b B
   --machine-id --json`. The plan now carries a `boot_check` object (below);
   a structural refusal is shown here with its text.
2. **Services.** The services `recsetup inspect` lists, with the enabled ones
   ticked; the user may add some. This is the guide's "Review Services" step,
   which must happen before the copy. Optional; Enter skips.
3. **Review.** The exact command (from the plan), and for A/B the line "Root B
   (`/dev/sda3`) will be overwritten with a copy of root A."
4. **Run.** `recsetup apply --root T <boot args> --machine-id [--service S…]
   [--options console=ttyS0,115200n8] --json`, then for A/B
   `recab verify-installation --root T --json`. The serial option is added when
   the live system's `/proc/cmdline` has `console=ttyS0`. The app shows elapsed
   time during the copy (`--json` turns off the step lines,
   `recsetup/apply.rs:58-60`). On failure: the error document, and "Run again"
   sends the *same* request, which resumes even after `recab init` saved its
   record (OS-21 rules, row 2), so a failed copy or boot-entry write is
   retried.
5. **Done.** Records the `boot` step and prints the unmount commands
   (`commands.unmount`, `install.ts:236-239`) and `reboot`. The app does not
   unmount or reboot by itself.

`boot-setup --print-command` prints the filled-in command and exits, for users
who want to type it. The guide points to it.

New recorded step in `/run/install/state.json`:

```json
"boot": { "done_at": "…", "result": {
  "mode": "ab", "slot_a": "/dev/sda2", "slot_b": "/dev/sda3",
  "root_device": null, "verified": true } }
```

`RECORDED_STEPS` becomes `["disk", "base", "setup", "boot"]` and `SHAPES`
gains a `boot` entry. `STATE_SCHEMA` stays 1: steps are optional and checked
one by one (`tools/tui/kit/install-state/src/index.ts:52-63`, `:94-108`), so
adding a step needs no bump. The only reader that would trip on a `boot`
step ("unknown step", `:97`) is an older app, and all apps ship on the same
medium; the file lives in `/run`, so no older file outlives a live session.

`recsetup plan --json` gains, for a boot request, `boot_check`: per slot the
device, PARTUUID, disk, size, GPT type, filesystem type, label and the verdict
of the structural check. `PLAN_SCHEMA_VERSION` goes to 2.

### 3. Changed answers after an interruption (OS-21)

New rules in `Progress::open` (`progress.rs:112-141`). The rows are checked
in this order; the first that matches decides.

| # | Saved progress | New request | Result |
|---|---|---|---|
| 1 | other filesystem or version | any | refused (unchanged rule, new text) |
| 2 | any | same request (same identity) | **resume**, also when `installation.json` exists (unchanged, `:118-121`). This is the retry `recab init` asks for after a failed copy or boot-entry write |
| 3 | any | different request, or `--restart`, and `installation.json` exists | refused (unchanged rule, new text) |
| 4 | none, or finished | different | start (unchanged) |
| 5 | unfinished, the saved request has no boot step, the new one has | boot request | refused unless `--boot-unfinished` (below) |
| 6 | unfinished | different, with residue (below) | refused unless `--keep-earlier` |
| 7 | unfinished | different | **replace**: the new request is saved, the finished-command list is kept, so identical steps are skipped and changed steps run |

`--restart` takes row 7's place: it forgets the finished-command list and
runs every step of the new request. Rows 1 to 3 still apply to it.

**Passwords always run.** `Progress::done` treats the passwords step like
`recab init` today (`progress.rs:153-156`): it is never counted as done. A
corrected password is therefore always applied, on a resume and on a
replace. The cost: any re-run of a request that sets passwords needs
`--passwords-stdin` again. `apply.rs:73` already asks for it only when a
password step will run, so the existing message ("pipe one name:password
line per account into recsetup apply --passwords-stdin") covers it. The
apps pass the passwords on every run.

**Residue (row 6).** On a different request, progress compares the saved
request with the new one, limited to steps the saved request finished:

- the saved request finished an autologin step and the new request has no
  `--autologin`;
- the saved request finished the passwords step with `--root-password` and
  the new request has no `--root-password`;
- the saved request finished a user step for a user the new request does not
  name, or names with other groups, shell or admin flag.

Each item is refused with the fact and an undo command, for example:

```
recsetup: refused: the earlier, unfinished attempt changed things this request does not undo:
  it turned on autologin for 'alice'; to turn it off:
    recchroot /mnt -- sed -i '/^[[:space:]]*autologin/d' /etc/reclogin.conf
  it created user 'alice' in groups wheel,video; this request names 'alice' without admin rights.
  An existing user is left as it is. To create it again:
    recchroot /mnt -- userdel -r alice
  it set a password for root; this request does not. To lock root again:
    recchroot /mnt -- passwd -l root
Undo these and run the command again, or keep them with --keep-earlier,
or start this step from scratch with --restart after undoing them.
```

With `--keep-earlier` the same lines become warnings in the result. Plain
replace (row 7) adds one warning: `the earlier, unfinished request was
replaced; steps it finished that this request repeats are not run again`.

**A boot request over an unfinished configuration (row 5).** Once the boot
step runs `recab init`, root B is a copy of root A and any different
configuration request is refused (row 3). So the boot request must not run
while a configuration request is unfinished. It is refused before anything
runs:

```
recsetup: refused: the configuration request in /mnt/var/lib/recsetup/apply.json did not finish:
  these steps did not run: Set the hostname…, Create user alice, Set the password of alice
The boot step copies root A to root B; after it, configuration can only change on the booted system.
Finish the configuration first: run system-setup and choose Run again, or run the same
recsetup apply command again. To install the boot loader anyway and configure the
booted system later, pass --boot-unfinished.
```

The list of steps that did not run comes from the saved request's plan,
rebuilt read-only, minus its finished commands. With `--boot-unfinished` the
boot request replaces the saved one (row 7) and the result warns that the
configuration was left unfinished and must be done on the booted system.
`boot-setup` reads the same refusal from `recsetup plan` and shows it on its
Devices page, before the user reaches Review.

New refusal texts (fact, then way forward):

- Initialized (row 3): "`/mnt` already has an A/B installation
  (`/mnt/var/lib/recab/installation.json`): root B is a copy of root A, so
  changing root A now would make them differ. Run the same command again to
  retry it, make this change on the installed system after it boots, or start
  the install again from the disk step."
- Other filesystem (row 1): "`/mnt/var/lib/recsetup/apply.json` was written
  for filesystem UUID=… but `/mnt` is UUID=…. If you re-created the
  filesystems, remove that file and run the command again."

### 4. The disk list (OS-33)

- `list-disks` leaves out type `loop` (and zram, as now). `inspect`, `plan` and
  `apply` still accept loop devices.
- New flag `recpart list-disks --all` lists every whole disk lsblk reports,
  loops included. This is the override.
- New field on each listed disk: `install_medium: bool`. True when the disk,
  or one of its partitions, backs the mount at `/run/live-media`
  (`recinit::live::LIVE_MEDIA_DIR`), read from the mount table and
  `/sys/class/block/<part>/..`. The text output prints
  `installer medium (in use, cannot be the target)`. `DISK_LIST_SCHEMA_VERSION`
  goes to 2.
- `disk-plan` shows such a disk dimmed with that line. By default it cannot
  be chosen, and the reason is on screen. `disk-plan --all` (passed through
  to `list-disks --all`) lists loops too and lets the medium be chosen; that
  is the app's override. `recpart apply` stays the real gate: it refuses a
  disk with a mounted partition (`ensure_disk_not_mounted`,
  `preflight.rs:237-263`), so choosing the medium under `--all` still fails
  there with recpart's own text.

## Changes by component

| Component | Change |
|---|---|
| `tools/recpart/src/slot.rs` (new) | `slot_b_structure(a, b) -> SlotFacts`: disk, size, GPT type, blkid type and label, verdict. Shared by recsetup and recab. |
| `tools/recpart/src/preflight.rs` | `list_disk_inventory(all: bool)` drops loops unless `all`; sets `install_medium`. |
| `tools/recpart/src/types.rs` | `DiskInventory.install_medium`; `DISK_LIST_SCHEMA_VERSION = 2`. Regenerate the TS types. |
| `tools/recpart/src/cli.rs` | `list-disks --all`; text line for the medium. |
| `tools/recab/src/installation.rs` | Call `slot_b::check` before saving the record; mkfs only on the "blank" or "empty ext4" verdicts or with the override; remove the unconditional fallback at `:218-224`. |
| `tools/recab/src/slot_b.rs` (new) | Content probe (read-only mount, `lost+found` rule, slot marker rule), refusal text with the candidate list. |
| `tools/recab/src/main.rs`, `lib.rs` | `--slot-b-erase <PARTUUID>` on `init`, carried in `InitLayout::Ab`. |
| `tools/recab/REQUIREMENTS.md` | One line under init: root B is checked before it is written; override named. |
| `tools/recstrap/src/bin/recsetup/plan.rs` | Structural check of `--slot-b` through recpart; `boot_check` in the plan; pass `--slot-b-erase`; `PLAN_SCHEMA_VERSION = 2`. |
| `tools/recstrap/src/bin/recsetup/request.rs` | `--slot-b-erase`, `--restart`, `--keep-earlier`, `--boot-unfinished`. |
| `tools/recstrap/src/bin/recsetup/progress.rs` | Ordered rules (same request resumes first, also after `recab init`); replace; residue refusal with undo commands and `--keep-earlier`; boot-over-unfinished refusal with `--boot-unfinished`; `--restart`; `done` never true for the passwords step; new refusal texts. `Progress::open` returns warnings to apply. |
| `tools/tui/apps/install/system-setup/src/presentation/pages.tsx` (phase 1) | Done page prints the filled-in boot command from the `disk` record through `bootArgs`. |
| `tools/tui/apps/install/boot-setup` (new, phase 2) | The app (pages above), stories on stand-ins like the other three. |
| `tools/tui/kit/install-state` | `boot` entry in `SHAPES`; `STATE_SCHEMA` stays 1. |
| `docs/content/src/install.ts` | `RECORDED_STEPS` adds `boot`; `StepResults.boot`; `EXAMPLE_DISK` slot devices become placeholders (`ROOT_A_PARTITION`, `ROOT_B_PARTITION`) in printed boot commands, so a copied line fails at "not a block device". |
| `docs/content/src/content/01-getting-started/06-installation-boot.ts`, `05-installation-config.ts`, `08-troubleshooting.ts`, `05-rec-tooling/02-…`, `12-recstrap.ts` | Option 1: `boot-setup`. Option 2: `boot-setup --print-command`, or the placeholder command with "use the devices `recpart apply` reported". |
| `tools/tui/apps/install/system-setup/src/presentation/pages.tsx`, `setup-screen.tsx` | "Next: run boot-setup." |
| `tools/tui/apps/install/disk-plan` | Show `install_medium` disks dimmed, unselectable by default; `--all` lists loops and makes the medium selectable. |
| `distro/contract/src/install_ux.rs` | `APPS` adds `boot-setup`. |
| `distro/builder` (products, `os-recipes`) | Build and install `boot-setup` beside the other apps. |
| `testing/install-tests/src/scenarios/install.rs` | Drop the loop filter (`:53`), skip `install_medium` disks instead. |

## Installed 1.0 systems

All four findings are about the live installer: `recsetup`, `recpart`, the
install apps and `recab init` run from the live medium. An installed 1.0
system never runs them again. No migration, no update step.

- recab is not in `base.tar.zst`: it is copied from the live medium at
  install time, and an update keeps the 1.0 binary in the new root
  (`docs/production-readiness-designs/README.md:395`). So installed 1.0
  systems do **not** get the new `recab` through `recab update` or
  `recupdate`. That costs nothing here: the changed code path (`init`) runs
  only from the live medium, and the new medium carries the new recab. No
  installed system needs it, so no delivery path and no manual step is
  planned for this topic. If the owner later ships recab in the base
  (README's open question), nothing in this design changes.
- The fix reaches users through new install media (the next LevitateOS and
  AcornOS ISOs).
- Until then, the 1.0 ISOs carry the old guide and tools. Mitigation: the
  website guide (docs-content) can be published with placeholders and this
  warning at once, before any new ISO: "On the 1.0 media, check the root B
  device with `lsblk -o NAME,SIZE,LABEL,FSTYPE` before the boot step: it must
  be the empty partition labelled ROOT_B on the disk you partitioned." See D6.

## Verification

No unit tests (AGENTS.md, Validation). CI keeps its quick checks: the
changed crates compile (`cargo check`), the TS apps and kit typecheck, and
`boot-setup` stories run on a stand-in recsetup like the other three apps.

Runtime self-checks in the code itself: `recab init` re-reads root B's
PARTUUID right before it mounts read-write and refuses if it changed since
the check; `recsetup apply` re-runs the structural check right before the
boot step even when `plan` already passed it.

Local CLI checks, run as root by the owner when everything is written (same
form as the existing root-only `tools/recpart/tests/loop_disk.rs`, which
drives the real binaries on loop devices):

- Root B guard: two loop disks. Root B candidates: an ntfs partition, a
  populated ext4, a partition on the other disk, a smaller partition, the
  empty ext4 recpart made. Run the real `recab init` on each. Expect four
  refusals with unchanged data (checksums before and after), one success,
  and `--slot-b-erase` succeeding only with the exact PARTUUID. Fail-before:
  run the same candidates against the current recab first; the ntfs one is
  reformatted, which shows the check catches the bug.
- `recpart list-disks --json` on a host with a loop device attached: no loop
  listed; with `--all`, listed.
- Progress rules on a loop-device target with the real `recsetup apply`
  (no stand-in): interrupt after the time-zone step and re-run with another
  hostname (replace); interrupt after the user and passwords steps and
  re-run with another password (the new password applies: `recchroot /mnt
  -- su` with it works); re-run without `--autologin` (refused with undo
  lines; passes with `--keep-earlier`); send the boot request while the
  configuration is unfinished (refused; passes with `--boot-unfinished`);
  break `recab init` after it saved its record (fill root B so the copy
  fails) and re-run the same request (resumes).

VM scenarios (local, libvirt session domains, `cargo xtask`):

- `install` (existing): must still pass unchanged; it uses recpart's fresh
  root B.
- `install-guards` (new `ScenarioId`): a domain with a second disk carrying
  an NTFS partition and an ext4 partition with a known file. Steps:
  `recpart list-disks --json` lists no loop and marks the medium;
  `recsetup apply --boot ab --slot-b <ntfs partition>` and `<ext4 partition>`
  are refused and both partitions are byte-identical afterwards (fail-before:
  the same steps against the 1.0 medium reformat the NTFS partition);
  interrupt a configuration apply after its time-zone step (kill it); send
  the boot request: it is refused as unfinished; re-run the configuration
  with a different hostname: it succeeds with the replace warning; the boot
  step then passes with the real root B; the installed system boots and has
  the new hostname.
- `boot-setup` run through the installer PTY belongs to the scenario OS-08 asks
  for (topic of OS-08); this design adds `boot-setup` to its list of apps.

## Owner decisions

- **D1** Boot step: phase 1 (filled-in command on `system-setup`'s Done
  page) now, then a fourth app `boot-setup`; or stop after phase 1; or a
  last page of `system-setup` instead of the app? Recommended: phase 1 with
  the root B check, then the fourth app.
- **D2** Root B size rule: equal to root A, or at least root A? Recommended:
  equal (the layout rule in both template and manual layouts); the override
  covers the rest.
- **D3** Override name and form: `--slot-b-erase <PARTUUID>` on `recab init`
  and `recsetup apply`. Recommended: yes, exactly as written.
- **D4** Changed answers after an interruption: replace by default before
  `recab init`; the passwords step always runs; refuse residue (autologin,
  root password, a dropped or changed user) unless `--keep-earlier`; refuse
  a boot request over an unfinished configuration unless
  `--boot-unfinished`; `--restart`? Recommended: yes. (Alternative: require
  `--replace` for any change.)
- **D8** Override names `--keep-earlier` and `--boot-unfinished` on
  `recsetup apply`, and `disk-plan --all` as the app's override for the
  installer medium. Recommended: yes, as written.
- **D5** `list-disks` hides loops by default (`--all` shows them) and marks,
  but does not hide, the installer medium. Recommended: yes.
- **D6** The 1.0 ISOs: keep offering them with the website warning, or
  withdraw them when the next media ship? Recommended: publish the website
  warning now; withdraw 1.0 media from the download page when the next ISOs
  pass `install` and `install-guards`.
- **D7** `boot-setup` includes the optional Services page. Recommended: yes;
  it replaces the typed "Review Services" step.

## Dependencies and size

- Touches the same `recab init` code as OS-04 (firmware `Boot####` entry),
  OS-16 (foreign `BOOTX64.EFI`) and OS-22 (mutable ESP check). Whoever builds
  those should build them in the same pass to avoid conflicts. Not blocked by
  them.
- OS-08 (installer PTY scenario): this design adds `boot-setup` to what that
  scenario must drive; it unblocks a full app-driven install there.
- `01-per-machine-state` (RAB-13) owns the re-create path in `recab copy`.
- OS-18 (A/B size, disk-plan passes no size) interacts with D2 only through
  equal slot sizes, which both keep.

Size: **L** overall. OS-03 M (recpart + recab + recsetup, root test),
OS-07 M (phase 1 S; phase 2 new app, guide, builder, contract), OS-21 M
(ordered rules, residue, boot refusal), OS-33 S.

## Review response

One reviewer, verdict "accept with changes", no uncovered findings.

- (major) The table refused every request once `installation.json` exists,
  which blocks the same-request retry after a failed copy or boot-entry
  write. **Accepted.** Checked: `progress.rs:118-121` resumes the same
  request before the refusal at `:125-131`, and `installation.rs:196-200`,
  `:255-260` rely on it. The table is now ordered; row 2 resumes the same
  request also after init; only a different request or `--restart` is
  refused (row 3). `boot-setup`'s "Run again" sends the same request.
- (major) Replace keeps the finished list, so a corrected password is
  skipped. **Accepted.** Checked: the step is always `recchroot <root> --
  chpasswd` (`plan.rs:436-453`). `Progress::done` now never counts the
  passwords step as done, like `recab init`; re-runs need
  `--passwords-stdin`, which `apply.rs:73-88` already asks for.
- (major) Residue list incomplete: autologin, root password, changed user.
  **Accepted.** Checked: `plan.rs:349-351`, `:419-425`, `:456-484`,
  `system-setup.sh:77-98`. Problem text corrected. Replace now refuses when
  any of these is left, with an undo command per item and the override
  `--keep-earlier`, which turns them into warnings.
- (major) The warning after a boot request sends the user into a refusal.
  **Accepted.** A boot request over an unfinished configuration is now
  refused before anything runs (row 5), names the steps that did not run,
  says how to finish them, and has the override `--boot-unfinished`, whose
  warning says configuration must then be done on the booted system.
- (major) Verification planned unit tests. **Accepted.** Replaced with CI
  compile and typecheck, runtime self-checks, root CLI checks on loop
  devices with fail-before steps, and the `install-guards` VM scenario.
- (minor) disk-plan blocks the medium with no override. **Accepted.**
  `disk-plan --all` makes it selectable; `recpart apply`'s mounted-disk
  refusal (`preflight.rs:237-263`) stays the real gate.
- (minor) Overlay is not a loop device; GUID case; marker constant.
  **Accepted.** Wording fixed; GPT type compared ignoring case
  (`policy.rs:20`); marker cited as `recinit::installed::IMMUTABLE_CONFIG`
  (`installed.rs:6`).
- (minor) A smaller OS-07 step exists, and the schema bump is not needed.
  **Accepted.** Phase 1 prints the filled-in command on `system-setup`'s
  Done page through `bootArgs`; the app is phase 2 (D1). `STATE_SCHEMA`
  stays 1, since steps are optional and checked one by one
  (`install-state/src/index.ts:52-63`, `:94-108`).
- (brief) recab ships outside `base.tar.zst`. **Corrected** the "Installed
  1.0 systems" section: updates do not deliver the new recab, and none is
  needed, because `init` runs only from the live medium.

