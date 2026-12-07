# Kernel hardening and mandatory access control

Findings covered: LEV-11 (medium).

Design only. Nothing here was built, booted or run. Every "works" below is a claim for the scenarios in "Verification" to prove.

## Problem (what is true today)

LEV-11 has three parts: no MAC policy, module signatures not enforced, lockdown forced off. The audit's reading holds, with the corrections below.

### SELinux: in the kernel, inert

- Neither the shared nor the variant kconfig names SELinux. `distro/variants/_shared/kconfig:596-610` sets only `SECURITY`, `SECURITY_NETWORK`, `SECURITY_PATH`, Landlock and the lockdown LSM. `distro/variants/{levitate,acorn}/kconfig` are 5 lines each.
- SELinux comes from the base config: `linux-compile.rhai:55` starts from `x86_64_defconfig`, which sets `CONFIG_SECURITY_SELINUX=y` and `CONFIG_SECURITY_SELINUX_BOOTPARAM=y` (`linux-7.3.4/arch/x86/configs/x86_64_defconfig:261-262`). Nothing guards these lines. The `kconfig_dropped` check (`linux-compile.rhai:59-62`) only covers lines our kconfig sets.
- The built configs of both kernels (`.artifacts/kernel/levitate/7.3.4-levitate/build/.config`, `.artifacts/kernel/acorn/6.18.63-acorn/build/.config`) have `SECURITY_SELINUX=y`, `SECURITY_SELINUX_DEVELOP=y`, `DEFAULT_SECURITY_SELINUX=y`, and `CONFIG_LSM="landlock,lockdown,yama,loadpin,safesetid,selinux,smack,tomoyo,apparmor,ipe,bpf"`.
- **Correction to the audit:** the LSM list names AppArmor, but AppArmor is not built (`# CONFIG_SECURITY_APPARMOR is not set`, and `# CONFIG_BPF_LSM is not set`). Smack, TOMOYO, LoadPin, SafeSetID and IPE are not built either. The active LSMs are capability, Landlock, lockdown, Yama and SELinux.
- No policy is shipped. The LevitateOS lock has `libselinux` and `libsemanage` (`distro/builder/os-recipes/sources/levitate-rpm-lock.rhai:130-131`; the audit named only the first). It has no `selinux-policy*`, no `policycoreutils` and no `libselinux-utils`. With no policy loaded and `SELINUX_DEVELOP=y`, SELinux allows everything. Every daemon runs with only its systemd unit's limits.
- `pam_selinux.so` is already in the login PAM stacks (`tools/reclogin/dist/pam/reclogin.levitateos:23,26`, `reclogin-autologin.levitateos:21,24`). Today it does nothing.
- **The same is true of AcornOS.** Its kernel has the same SELinux and LSM settings, and Alpine has no SELinux userland or policy that would fit.
- Labels can be stored and copied. Roots and `/var` are ext4 (`tools/recinit/templates/init_installed.template:143,167`). recab copies xattrs (`tools/recab/src/sync.rs:157-158`, `filesystem.rs:346-420`). recstrap copies with `--preserve=xattr` (`tools/recstrap/src/bin/recstrap/rootfs.rs:16-17`).
- One thing matters a lot for the design: **a root is not one build-time image after the first update.** `recab update` copies the booted root to the other root. Then `recipe --system apply-release` writes the release into it (`tools/recab/src/update.rs:1-20`). So build-time labels alone would go stale. The client must label.
- The kernel lets anyone who owns a file, or holds the capability, set `security.selinux` to any value before a policy is loaded (`linux-7.3.4/security/selinux/hooks.c:3398-3399`). recinit runs before systemd loads the policy, so it can label with no special rights.
- **Where Fedora keeps the policy store.** libsemanage keeps its module store under `/var/lib/selinux/<type>/active` by default. On this host's EL10 `selinux-policy-targeted`, the RPM payload itself carries both the store and the built policy (`rpm -ql` lists `/etc/selinux/targeted/policy/policy.35` and `/var/lib/selinux/targeted/active/policy.kern`, neither a ghost). On an A/B system, `/var` is the shared partition (`init_installed.template:170`), and `recab copy` skips it (`tools/recab/src/inventory.rs:21-29`). So a store in `/var` would be shared by both roots and out of step with at least one of them.
- **Edited `/etc` files survive an update.** Recipe keeps an administrator-edited file under `etc/` and writes the new one beside it as `NAME.recipe-new` (`tools/recipe/src/system.rs:658-665,686-689`). `setsebool -P` and `semodule -i` rewrite `/etc/selinux/targeted/policy/policy.<N>` and the file contexts. So after a local SELinux change, a later update would keep the old binary policy unless something rebuilds it.

### Module signatures: signed, not enforced

- `MODULE_SIG=y` is not set by us. `SECURITY_LOCKDOWN_LSM` selects it (`linux-7.3.4/security/lockdown/Kconfig:4`), and `MODULE_SIG_ALL=y` and `MODULE_SIG_SHA512=y` follow from it. `# CONFIG_MODULE_SIG_FORCE is not set`. So an unsigned module loads and only taints the kernel. Nothing in our kconfig guards these lines either.
- The signing key is made fresh by each kernel build: `certs/signing_key.pem` sits in the build tree (`.artifacts/kernel/levitate/7.3.4-levitate/build/certs/`). The published kernel asset holds only `kernel.release`, `.config`, `vmlinuz` and the modules (`xtask/src/tasks/kernels/publish.rs:553-557`). The debug asset holds `System.map` and `.config` (`:558`). The private key is never published. So no one else can sign a module for a shipped kernel. That is good, and the design keeps it. But the key stays on the build machine after upload, and no check stops a later change from packaging it.
- The kernel's `module.sig_enforce` is a `bool_enable_only` parameter (`linux-7.3.4/kernel/module/signing.c:22-23`). It can be set on the command line, or switched on at runtime through `/sys/module/module/parameters/sig_enforce`. Once on, it cannot be switched off until the next boot.
- No recipe builds or ships an out-of-tree module today. Grep finds no `.ko`, `dkms` or `kmod` build in `recipes/*.rhai`. The NVIDIA recipe (REC-26) is not written (`recipes/steam.rhai:64`).
- The installed initramfs loads its storage modules with `busybox insmod` from the kernel's own signed modules (`init_installed.template:70-78`). Modules are stored uncompressed, so their signature trailers are intact.
- **kexec is a way around it.** Both kernels have `CONFIG_KEXEC=y` (Levitate `.config:328`, from the defconfig). With lockdown off, root can `kexec_load` any kernel with any command line, `module.sig_enforce=0` included, without a firmware reboot and without touching the ESP. Nothing in the repository uses kexec (no `kexec-tools` in either lock, no `kexec` in recab or recinit).
- Hibernation (`CONFIG_HIBERNATION=y`, `.config:585`) is another way, but only across a resume. No installed entry sets `resume=`, and installs have no swap (LEV-12), so it is not reachable by default.

### Lockdown: forced off

- `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y` (`_shared/kconfig:603`). The lockdown LSM is built and early (`:601-602`). The command line accepts only `lockdown=integrity` or `lockdown=confidentiality` (`linux-7.3.4/security/lockdown/lockdown.c` `lockdown_param`). No boot entry sets either.
- Topic 12 (`12-uefi-boot-chain-and-secure-boot.md`, "Lockdown") already designs raising lockdown to `integrity` in recinit when Secure Boot is on. It leaves `MODULE_SIG_FORCE` off and leaves the case with Secure Boot off to this topic.

### Boot options reach installed systems in one way only

- Installed boot entries are written by recab: `root=…`, `ro rootwait panic=10`, the A/B option, then the user's extra options (`tools/recab/src/entry.rs:17,123-149`). An update copies the booted entry's options to the new entry (`tools/recab/src/boot.rs:258-285`). So a new kernel option added by a release would not reach installed 1.0 entries unless recab rewrote them.
- What does reach them is the update's kernel and initramfs. Every release carries `boot.tar.zst` with exactly `vmlinuz` and `initramfs.img` (`distro/builder/src/update_release.rs:27-29`). `recab update` and `recupdate apply` install them for the new root (`boot.rs:276-284`, `update.rs` step 4).
- **`audit=1` is not on installed systems.** It is in the builder's `shared_tokens` (`distro/builder/src/release.rs:57-68`), which only the live, emergency and debug entries of the medium use. Installed entries carry only what `entry.rs` writes. Kernel audit records from before auditd starts go to the kernel log, and so to the journal.

### recab does not reach installed systems

- recab is not in the base. recsetup copies the live medium's `/usr/bin/recab` into an A/B target at install time, and `base.tar.zst` has no `usr/bin/recab` (`distro/builder/src/pipeline/live_tools.rs:35-47`, `ToolLayer::Overlay`; topic 24, "Constraints"). Every root keeps the 1.0 recab after any number of updates. Mutable installs never get recab at all.
- Recipe and recupdate are in the base (`live_tools.rs:48-49`, `ToolLayer::Rootfs`), so a release delivers them.
- So this design must not depend on a new recab for anything that has to work on a 1.0 system. Anything recab adds reaches only new installs, until topic 24's D5 moves recab into the base.

## Constraints and prior decisions

- Recipe is the package manager and Ginux the sandbox. MAC must not break Recipe's Ginux launches (overlay, namespaces, Landlock). Ginux's 4% overhead budget still applies.
- No feature calls an AI model. AVC reports are text the user can hand to their own agent.
- Gates always have an override, and the text gives facts and the way forward. That rules out `MODULE_SIG_FORCE=y` (no override short of a new kernel) and an SELinux mode that cannot be changed at boot.
- AcornOS stays small and strict, on musl. No glibc-only tooling goes onto it.
- Read-only `/etc` on A/B roots. Persistent SELinux changes (`semanage … -P`, `semodule -i`, `setsebool -P`) write `/etc/selinux`. On A/B they follow the recab model: copy A to B, change B, reboot into B.
- RPM scriptlets never run. `fedora-rpm-package-effects.rhai` redoes what they would have done. Any policy package whose effect lives in a scriptlet needs the same treatment. The build domain has no `chroot` (`fedora-rpm-package-effects.rhai:102`). Target tools run through the tree's own loader and libraries (`:150`, `root-effects.rhai:49-50`).
- No backwards-compatibility layer, but installed 1.0 systems exist. The first update that brings a policy must label a system that has never had labels. It must do so with the 1.0 recab, because recab is not delivered.
- No unit tests. CI stays quick. VM proofs run locally through `cargo xtask` scenarios, with fail-before checks inside them.

## Options considered

1. **`MODULE_SIG_FORCE=y` in kconfig.** Rejected. It has no override, so an out-of-tree module (NVIDIA) could never load on that kernel. That breaks the override rule.
2. **`module.sig_enforce=1` written into boot entries by recab.** Rejected. It does not reach 1.0 entries, because updates copy the old options and the 1.0 recab writes them. The user also could not remove it, because recab would add it back.
3. **recinit switches `sig_enforce` on unless the command line says `module.sig_enforce=0`.** Chosen. It reaches 1.0 systems with the update's initramfs. The override is the kernel's own parameter name. The kernel accepts `=0` when the value is already off, so the token is harmless.
4. **Lockdown `integrity` always (`LOCK_DOWN_KERNEL_FORCE_INTEGRITY`).** Rejected, as in topic 12. With Secure Boot off, root can replace the kernel or the boot entry on the ESP, so lockdown protects little. It also blocks hibernation and unsigned modules.
5. **AppArmor on LevitateOS.** Rejected. Fedora maintains no AppArmor profiles. We would write and maintain every profile ourselves.
6. **SELinux with Fedora's targeted policy on LevitateOS.** Chosen. Fedora maintains it for the exact packages we ship: NetworkManager, cupsd, avahi, bluetoothd, firewalld, chronyd, sshd and power-profiles-daemon all get confined domains. Users and unknown programs stay `unconfined_t`, so Recipe programs and Ginux keep working.
7. **Label at build time only (labels in the EROFS image, copied at install).** Rejected as the only mechanism, because updates rebuild the root on the client (see Problem). The client labels instead, so the build does not need to.
8. **Relabel with Fedora's `selinux-autorelabel` (`/.autorelabel`, permissive pass, extra reboot).** Rejected. The root is read-only and the flag file lives on it. It also costs a second reboot. recinit can label before the policy loads, with no extra reboot.
9. **AcornOS: AppArmor from Alpine, or SELinux.** Both rejected for 1.x. Alpine has no SELinux policy, and OpenRC and busybox do not handle labels. Alpine's AppArmor profiles are few, so we would maintain a second MAC system. Deferred, with the facts in the release notes.
10. **Per-unit systemd sandboxing only (`ProtectSystem=`, `NoNewPrivileges=` and so on).** Not chosen as the MAC answer, because it does not confine Fedora's daemons. It still helps our own root daemons. Noted as follow-up work for `recupdate` in topic 03.
11. **Relabel trigger written by recab (a marker file after `copy` and `update`).** Rejected as the main trigger. recab is not delivered, so the 1.0 recab would never write it, and mutable installs have no recab. The trigger is the initramfs instead (C3), which every release does deliver. A recab marker stays as an extra for `recab copy` plus edits, once recab is in the base.
12. **Full `setfiles -F` of `/var` whenever the policy changes.** Rejected after review. `/var` holds every home. A full pass would block boot after many policy updates, run again on every switch between roots with different policies, and wipe labels a user set on purpose. The full pass runs once. Later passes touch only the specs that changed (C3).
13. **Turn `CONFIG_KEXEC` off.** Rejected. It needs a kernel republish to reach anyone, and it has no override. recinit sets the one-way `kernel.kexec_load_disabled` instead (A2), which reaches 1.0 systems with the initramfs.

## Design

Three parts. A and B apply to both OSes. C applies to LevitateOS only.

### A. Module signature enforcement (both OSes)

1. **Pin what we depend on.** Add these lines to `_shared/kconfig` under `# === SECURITY ===`, so `kconfig_dropped` fails the build if any of them goes away:
   `CONFIG_MODULE_SIG=y`, `CONFIG_MODULE_SIG_ALL=y`, `CONFIG_MODULE_SIG_SHA512=y`, `CONFIG_AUDIT=y`, `CONFIG_SECURITY_LOCKDOWN_LSM=y` (already there).
   `MODULE_SIG_FORCE` stays unset. Both built configs already carry every one of these lines, so the pins need no kernel republish.
2. **Enforce at boot.** In the installed init (`init_installed.template`, before the `insmod` loop at `:70`) and the live init (`init_tiny.template`, before the loop at `:55`), run:
   ```sh
   case " $(busybox cat /proc/cmdline) " in
       *" module.sig_enforce=0 "*)
           msg "Module signature checks are off (module.sig_enforce=0 on the command line)." ;;
       *)
           echo 1 > /sys/module/module/parameters/sig_enforce \
               || msg "WARNING: could not turn on module signature checks: unsigned kernel modules will load."
           [ -w /proc/sys/kernel/kexec_load_disabled ] && echo 1 > /proc/sys/kernel/kexec_load_disabled \
               || msg "WARNING: could not turn off kexec: root can start another kernel without a reboot." ;;
   esac
   ```
   A failure warns and the boot goes on. A boot must never fail for this.
   - `kexec_load_disabled` is one-way until reboot, like `sig_enforce`. It closes the kexec route around enforcement (Problem). The override is the same token: whoever accepts unsigned kernel code with `module.sig_enforce=0` gets kexec back too. Nothing in the system uses kexec, so nobody loses a feature by default (**D11**).
3. **Build check.** The check runs once, where a bundle is accepted, not in the readiness probe. `bundle_mismatch` (`metadata.rhai:88-102`) is called on every readiness evaluation (`linux.rhai:55`, `linux-prebuilt.rhai:65`, `pipeline/kernel.rs:146-168`) and must stay cheap. The new check is Rust, in `distro/builder/src/pipeline/kernel.rs`:
   - `install` (`:172-224`) runs it after the recipe returns and before `select_kernel_bundle`. `check_kernel_installed` (`:227-234`), the release build's check, runs it too.
   - It reads the last 28 bytes of every `*.ko` under `staging/usr/lib/modules/<release>/` and checks for the kernel's marker `~Module signature appended~\n`. A module without it refuses the bundle and its path is named. Reading a short tail of each file takes well under a second for a few thousand modules.
   - `kernel publish` runs the same check before packaging.
4. **Key hygiene.** `kernel publish` refuses to package if any staged path matches `signing_key.pem` or `*.priv`. After a successful `upload` step it deletes `build/certs/signing_key.pem`, so the key of a published kernel exists nowhere (**D7**). A later `package` rerun of the same build then fails with "the signing key of this build was deleted after upload; run `kernel publish <distro> --from config` to build again". The Recipe-built kernel (`linux-compile`) keeps its key in the local store. That store is never published, so nothing changes there.
5. **Out-of-tree modules.** When Secure Boot is on, topic 12's shim and MOK flow plus `INTEGRITY_MACHINE_KEYRING` let a user's own key sign a module. When Secure Boot is off there is no trusted way to add a key. A future module recipe (NVIDIA, REC-26) must say so in its text: "This driver is a kernel module that LevitateOS did not sign. With Secure Boot on, sign it with your enrolled key (`recipe` prints the command). Otherwise add `module.sig_enforce=0` to the `options` line of your boot entry under `/boot/efi/loader/entries/` (updates keep it), then restart." The recipe never edits the boot entry itself.

What it buys, stated honestly in the `docs/content` security notes: with Secure Boot off, it stops a root-level attacker from loading a kernel module, or starting another kernel through kexec, without a reboot. A persistent change needs an altered boot entry or initramfs on the ESP, or a tainted kernel, and those are visible. It does not stop someone who can rewrite the ESP and reboot, and it does not cover a tampered hibernation image (not set up by default). Topic 12 closes the ESP gap with Secure Boot.

### B. Lockdown (both OSes)

- **With Secure Boot on:** topic 12 raises lockdown to `integrity` in recinit. That design is unchanged.
- **With Secure Boot off:** no lockdown by default (**D6**). `LOCK_DOWN_KERNEL_FORCE_NONE=y` stays, because it only sets the starting level. The security page documents the opt-in: add `lockdown=integrity` to the boot entry's options. It costs hibernation and unsigned modules.
- **Seeing the state.** The security page names the plain commands, which work on every system today: `cat /sys/module/module/parameters/sig_enforce`, `cat /proc/sys/kernel/kexec_load_disabled`, `getenforce` and `cat /sys/kernel/security/lockdown`. `recboot status` (topic 12) and `recab status` also show them once those tools reach the root (see "Installed 1.0 systems").

### C. SELinux on LevitateOS

**C1. Packages.** Add these to the base lock (`levitate-rpm-lock.rhai`), from Fedora 45:
- `selinux-policy`, `selinux-policy-targeted`
- `policycoreutils`, for `setfiles`, `restorecon`, `load_policy`, `semodule`, `setsebool`, `fixfiles`
- `libselinux-utils`, for `getenforce`, `setenforce`, `matchpathcon`
- `libsepol`, plus whatever the lock resolver pulls in.

`policycoreutils-python-utils` (`semanage`, `audit2allow`) needs Python. It goes into a new optional recipe, `recipes/selinux-tools.rhai`, not into the base (**D8**).

The policy step in `fedora-rpm-package-effects.rhai`:
- Expects the payload to carry `etc/selinux/targeted/policy/policy.<N>`, as EL10's does. If it does not, it builds it with the tree's own `semodule -p <root> -s targeted -B -n`, run through the tree's loader and libraries (the `root-effects.rhai:49-50` helper, as `ca_trust` does). Not through `chroot`, which the build domain lacks (`:102`).
- **Moves the store onto the root.** It merges the contents of `var/lib/selinux` into `etc/selinux`, so the store sits at `etc/selinux/targeted/active`, and sets `store-root = /etc/selinux` in `etc/selinux/semanage.conf`. The image then has no `var/lib/selinux`. The store now travels with each root: `recab copy` and an update's copy carry it, and it always matches that root's policy.
- Installs `levitate.cil` with the tree's `semodule -p <root> -n -i` (same mechanism).
- Fails if, afterwards, `policy.<N>` is missing, `var/lib/selinux` still exists, or `semodule -p <root> -l` does not list `levitate`.

**C2. Configuration in the image.**
- `/etc/selinux/config`: `SELINUX=permissive` in the first release that ships the policy, then `SELINUX=enforcing` (**D2**). `SELINUXTYPE=targeted`.
- A small LevitateOS policy module, `distro/selinux/levitate.cil`. It holds only what Fedora's policy lacks:
  - File contexts for our own programs. `/usr/bin/reclogin` gets `xdm_exec_t`, so the greeter runs as `xdm_t` like sddm and gdm on Fedora (**D4**). `recab`, `recupdate`, `recipe`, `recstrap` and `recsetup` stay `bin_t`, so they run unconfined. They write whole roots and labels, and confining them is out of scope for 1.x.
  - Equivalences, if Fedora's `file_contexts.subs_dist` lacks them: `/var/home` → `/home` and `/var/roothome` → `/root`. Fedora ships both for its ostree systems; the build checks they are there.
  - Allow rules found during the permissive release (C6). Each rule carries a comment naming the denial and the scenario that showed it.
- `/usr/lib/tmpfiles.d/levitate-selinux.conf` with `z /tmp - - - -`. recinit mounts `/tmp` as tmpfs before the policy loads (`init_installed.template:185`), so its root gets the generic `tmpfs_t`. systemd relabels `/dev` and `/run` after it loads the policy, but not `/tmp`. This line restores `tmp_t` early in boot. `/home` and `/root` are bind mounts of `/var/home` and `/var/roothome` (`:179-182`), so they carry the labels the `/var` pass gives them (C3).
- `/etc/selinux` stays on the read-only root. **Lasting changes on A/B** follow the recab rule:
  `recab copy`, then `chroot /run/recab/other setsebool -P -N <bool> on` (or `semanage … -N`, `semodule -n -i …`), then `recab boot-other`.
  The `-N` and `-n` flags stop the tools from loading the other root's policy into the running kernel. The store is on the other root (C1), so the tools find it. The `selinux-tools` recipe text gives these exact commands.
- **Local changes across an update.** The update copies the booted root, store and local changes included. Then Recipe applies the release. It keeps the edited generated files (`policy.<N>`, the file contexts) and writes the release's ones beside them as `.recipe-new` (`system.rs:658-665`). The release's own modules under `active/modules/100` were not edited, so they are replaced. recinit then rebuilds (C3 step 1): the policy comes from the new modules plus the local ones. Without that step the new root would boot the old binary policy (**D10**).

**C3. Labelling: recinit labels each root on its first start, before the policy loads.**

The trigger is the initramfs, not recab. Each installed initramfs carries a label key, `{{LABEL_KEY}}`: the content key of the rootfs it was built for, filled in by the builder. A release always brings a new initramfs (`boot.tar.zst`), so the first start of an updated root sees a new key. A plain restart sees the same key. Going back to the other root runs that root's own initramfs, with that root's own key.

State on disk:

| Path | Written by | Content |
|---|---|---|
| `/.selinux-labels` on each root | recinit | one line: `{{LABEL_KEY}}` and the `sha256` of the root's `file_contexts` set (`file_contexts`, `.homedirs`, `.subs`, `.subs_dist`, `.local`) |
| `/var/.selinux-labels/stamp` | recinit | the same line, for the shared `/var` |
| `/var/.selinux-labels/file_contexts` | recinit | a copy of the `file_contexts` set the last `/var` pass used, for the next changed-specs pass |
| `/.selinux-relabel` on a root | recab, after `copy` (once recab is in the base) | empty marker: "this root was edited since it was labelled" |

The label step runs only when the root has `/etc/selinux/config` with `SELINUX` other than `disabled`, and the command line has no `selinux=0`. It runs the root's own tools through `chroot`, with `/proc`, `/sys` and `/dev` bound in for the pass. So a 1.0 system's tools play no part, and the initramfs gains no tools.

**The root pass.** On A/B it sits after `e2fsck` and before `blockdev --setro` (`init_installed.template:121-141`). The root is briefly mounted read-write at `{{NEWROOT}}`. It runs when `/.selinux-labels` is missing or differs, or `/.selinux-relabel` exists.
1. If any `etc/selinux/**/*.recipe-new` exists, run `chroot {{NEWROOT}} semodule -n -B`, then remove those `.recipe-new` files. This rebuilds the policy from the store (C2, "Local changes across an update").
2. `chroot {{NEWROOT}} /usr/sbin/setfiles -F -x -e /var -e /home -e /root -e /run -e /tmp <file_contexts> /`. Roots hold no labels a user set by hand: recab and Recipe write them. So `-F` is safe here. A root takes about a minute on an SSD.
3. Write the stamp, remove the marker, sync, unmount, and go on to the existing read-only mount.

**The `/var` pass.** On A/B it sits after the `/var` mount, the `roothome` copy and the `/home` and `/root` bind mounts, and before the tmpfs mounts (`:170-183`). The root is read-only by then. `/var` is writable.
- It runs only when the root pass ran in this boot and the `/var` stamp differs. So a restart, or going back to an older root, never touches `/var`.
- **No stamp (first labelling):** `chroot {{NEWROOT}} setfiles -x /var`. This labels every file, once. It takes as long as `/var` has files. There is no `-F`: files have no labels yet, and later runs must not reset customizable types a user set (for example with `chcon`).
- **Stamp present:** only the specs that changed. recinit compares the saved `file_contexts` set with the root's, the same way Fedora's own `fixfiles -C` does on a policy update. Each changed regex is cut back to its fixed path prefix. Prefixes outside `/var`, `/home` and `/root` are dropped, and `/home` and `/root` map to `/var/home` and `/var/roothome`. It runs `chroot {{NEWROOT}} restorecon -R` on each, with no `-F`. Most policy updates change few specs, so this takes seconds.
- Then write the stamp and the `file_contexts` copy.
- **Older policy:** if the booted root's policy is older, the pass does not run (its stamp already matches). Files created under the newer policy keep types the older policy may not know. They show as `unlabeled_t` until the next update relabels them. That is fine in permissive. In enforcing, `unconfined_t` users can still reach them, and the rollback is a safety path, not a place to stay.

**Progress and failure.**
- Both passes print `Labelling files for SELinux (first start of this root)…` and a file count every 10 s. The first `/var` pass also prints `This happens once. It takes longer when /var holds many files.`
- **On failure** recinit prints: `SELinux labelling failed: <setfiles error>. This root may not start correctly. The previous root starts again next time if this one does not finish starting. To start this root without SELinux enforcement, press e in the boot menu and add enforcing=0.` The boot goes on. The A/B one-time boot rule (topic 14) is the safety net. The stamp is not written, so the next start tries again.

**Mutable installs** (no A/B option, no recab, updated by `recupdate apply`, which also installs the release's initramfs). The root is writable and `/var`, `/home` and `/root` are directories on it (`init_installed.template:146-170`: the `/var` mount is inside `if [ -n "$IMMUTABLE" ]`). The same two passes run, at the same point as the A/B root pass:
- the root pass with the same excludes;
- the `/var` pass applied to the root's own `/var`, `/home` and `/root`, with the same first-time and changed-specs rules and the stamp under the root's `/var/.selinux-labels/`.

**recab and Recipe.**
- recab's xattr copy (`sync.rs:157-158`) needs no change. When a policy is loaded, it copies labels from the booted root, which the loaded policy knows. Files that `apply-release` adds get inherited labels until the next start relabels them.
- `/.selinux-labels` is a root file, not a slot file (`immutable.rs:16`). So `recab copy` carries it together with the labels it describes. That is correct: the copy holds the same files and labels.
- Once recab is in the base (topic 24, D5), `copy` writes `/.selinux-relabel` as its last write, so edits made in the other root after the copy are relabelled. `compare` and `inventory` ignore the two root stamp files. Until then the 1.0 recab's `compare` lists `/.selinux-labels` as a difference between roots. That is accurate and harmless.
- Recipe in mutable mode installs into the running root while the policy is loaded. After a `--system` install, when `/sys/fs/selinux/enforce` exists and the target is `/`, it runs `restorecon -R` on the paths it wrote. On A/B, Recipe writes the other root, and the next start relabels it, so Recipe does nothing there. User installs need nothing: inherited home labels are correct.

**C4. Live media: SELinux off.** The builder's live, emergency and debug entries of LevitateOS add `selinux=0` (`distro/builder/src/release.rs` `shared_tokens`, `:57-68`, as a LevitateOS-only token) (**D3**). The live root is a read-only EROFS image with a passwordless root console, so confining it gains nothing. The installer needs no labels either, because the installed system's first start labels everything (C3). The build therefore never computes labels.

**C5. Login and guest.**
- With reclogin as `xdm_t`, `pam_selinux open` puts user sessions in `unconfined_u:unconfined_r:unconfined_t`, as on Fedora. Nothing changes for users.
- Phase 2 (**D5**, after topic 10): map the guest account to `xguest_u` in `levitate.cil` (`(userprefix …)` / seusers). Fedora's xguest has no `su` or `sudo`, no network administration, and cannot run programs from home or `/tmp`. That enforces in the kernel what topic 10 enforces with polkit rules.

**C6. Rollout.**
- **Release N (permissive):** policy, labelling and the AVC scenario ship. Denials are logged by auditd to `/var/log/audit/audit.log` once it runs (`audit-rules.rhai`). Before that, installed systems have no `audit=1` (Problem), so early denials go to the kernel log and the journal. The scenario and the denial count read both. Every denial the scenarios find either becomes a rule in `levitate.cil` with a comment, or a fix in our code.
- Expected early findings, checked in the permissive release: the tmpfs and bind mounts recinit makes before the policy loads. The `z /tmp` line (C2) should cover `/tmp`. Any denial left becomes a fix in C2.
- **Release N+1 (enforcing):** only when the `selinux` scenario reports no denials outside its allow-list, and the owner has used release N for a while without problems (**D2**).
- **Overrides,** in the release notes and on the security page: `enforcing=0` (permissive for one boot), `selinux=0` (off for one boot), both added at the boot menu with `e` or kept in the boot entry's `options` line. `setenforce 0` works at runtime, because `SELINUX_DEVELOP=y` stays.
- **Denial reports for users:** the System app's health view, and `recab status` once recab is in the base, show "SELinux denied N actions since boot". They give the commands `ausearch -m avc -ts boot` and `journalctl -k -b -g 'avc:'`. They also offer the "copy for your agent" hand-over text: the denials, the release, and the expected behaviour. It never calls a model. Until the new recab arrives, the security page gives the same two commands.

**C7. Kernel config.** The SELinux pins go in `distro/variants/levitate/kconfig`, not in `_shared`: `CONFIG_SECURITY_SELINUX=y`, `CONFIG_SECURITY_SELINUX_BOOTPARAM=y`, `CONFIG_SECURITY_SELINUX_DEVELOP=y`. The variant file's header ("The kernel policy itself is shared") gets a line saying SELinux is the one policy difference. `kconfig_text` joins the shared file and then the variant file (`distro/builder/src/pipeline/kernel.rs:273-285`), and `kconfig_dropped` checks every line on its own (`metadata.rhai:117-139`). A `=y` in `_shared` and a `=n` in the AcornOS file would therefore always fail one of them.

AcornOS sets `CONFIG_SECURITY_SELINUX=n` in `distro/variants/acorn/kconfig` (**D1**). It has no policy, and a small, strict system should not carry an LSM it never uses. Removing SELinux there changes the `CONFIG_LSM` default list only by dropping that name. The published AcornOS 6.18.63 kernel has `SECURITY_SELINUX=y`, so `linux-prebuilt`'s `_check_config` (`linux-prebuilt.rhai:48-55`) will refuse it once the pin lands. **The AcornOS kernel must be republished** (`cargo xtask kernel publish acorn`) in the same change. The LevitateOS kernel already matches its pins and needs no republish.

### AcornOS summary

AcornOS gets A and B (signature enforcement and kexec off through recinit, lockdown through topic 12). It gets no MAC policy in 1.x. Its release notes and security page say: "AcornOS has no mandatory access control policy. Services run with OpenRC's limits. Landlock confines Recipe's sandboxed programs." Revisit when an Alpine-maintained policy set exists.

## Changes by component

| Component | Change |
|---|---|
| `distro/variants/_shared/kconfig` | Pin `MODULE_SIG`, `MODULE_SIG_ALL`, `MODULE_SIG_SHA512`, `AUDIT`. Comment on why `MODULE_SIG_FORCE`, `LOCK_DOWN_KERNEL_FORCE_NONE` and `KEXEC` stay as they are. |
| `distro/variants/levitate/kconfig` | Pin `SECURITY_SELINUX`, `SECURITY_SELINUX_BOOTPARAM`, `SECURITY_SELINUX_DEVELOP`. Header line on the one policy difference. |
| `distro/variants/acorn/kconfig` | `CONFIG_SECURITY_SELINUX=n` (D1). Republish the AcornOS kernel in the same change. |
| `distro/builder/src/pipeline/kernel.rs` | Signature-trailer check of every `.ko`, in `install` and `check_kernel_installed`. Not in `bundle_mismatch`, which readiness calls. |
| `xtask/src/tasks/kernels/publish.rs` | Run the trailer check. Refuse packaging if a staged path is a private key. Delete `certs/signing_key.pem` after `upload` (D7), and give the rerun message. |
| `tools/recinit/templates/init_installed.template`, `init_tiny.template`, `src/installed.rs`, `src/live.rs` | `sig_enforce` and `kexec_load_disabled` step with the `module.sig_enforce=0` override (both inits). Installed init only: `{{LABEL_KEY}}`, the root pass (with the `semodule -B` rebuild) and the `/var` pass, for A/B and mutable, with stamps, progress and failure text. |
| `distro/builder` (installed initramfs build) | Fill `{{LABEL_KEY}}` with the rootfs content key. |
| `tools/recab/src/ab.rs` | Write `/.selinux-relabel` after `copy`. Reaches only new installs until topic 24 D5. |
| `tools/recab/src/{compare.rs,inventory.rs}` | Ignore the root stamp files. Same delivery note. |
| `tools/recab` status JSON (schema bump) | `selinux: {mode, denials_since_boot}`, `module_sig_enforce`, `kexec_load_disabled`. The System app shows them when present. |
| `tools/recipe` (system install, mutable mode) | `restorecon -R` on written paths when SELinux is enabled and the target is `/`. |
| `distro/builder/os-recipes/sources/levitate-rpm-lock.rhai` | Add the policy and tool packages (C1) at the next relock (topic 03's process). |
| `distro/builder/os-recipes/fedora-rpm-package-effects.rhai` | Check or build `policy.<N>` through the tree's loader. Move the store to `/etc/selinux` and set `store-root`. Install `levitate.cil`. Write `/etc/selinux/config` and the tmpfiles line. |
| `distro/selinux/levitate.cil` (new) | File contexts for reclogin, the equivalence checks, the guest mapping in phase 2, and allow rules found in permissive. |
| `recipes/selinux-tools.rhai` (new, LevitateOS only) | `policycoreutils-python-utils`. Text gives the copy, `-N`, boot-other commands for A/B. |
| `distro/builder/src/release.rs` | `selinux=0` on LevitateOS live, emergency and debug boot entries (D3). |
| `docs/content` security page, release notes (topic for LEV-16) | What each layer does and does not protect (kexec and hibernation named). Overrides: `enforcing=0`, `selinux=0`, `module.sig_enforce=0`, `lockdown=integrity`. The plain status commands. AcornOS's lack of MAC. |
| `distro/contract/src/registry.rs` and `testing/install-tests` | New scenarios (Verification). |

## Installed 1.0 systems

- **What a release delivers:** the base (Recipe, recupdate, the policy packages, `/etc/selinux`) and `boot.tar.zst` (kernel and initramfs). It does not deliver recab (Problem). Everything below that must work on 1.0 lives in the base or the initramfs.
- **Module signature enforcement and kexec off** reach 1.0 systems with the first update built after this lands. The 1.0 `recab update` writes the release's initramfs for the new root (`update.rs` step 4). That initramfs carries the new recinit. No boot entry changes. Going back to the 1.0 root restores the 1.0 behaviour, because its own initramfs is untouched.
- **SELinux** reaches 1.0 LevitateOS systems with release N. The 1.0 recab copies the 1.0 root and the 1.0 Recipe applies release N, which includes the policy, the store under `/etc/selinux` and `/etc/selinux/config`. The new root has no `/.selinux-labels`, so its new initramfs labels it on its first start. `/var` has no stamp, so it is labelled fully, once. No recab change is needed for any of this.
  - Release N is permissive, so a labelling gap cannot stop the first start.
  - A user who skips from 1.0 straight to N+1 (enforcing) still gets the same full labelling before the policy loads. The `selinux-upgrade` scenario covers this path.
  - Later updates (N to N+1 and on) are made by the same 1.0 recab. They still relabel, because the trigger is the new initramfs's label key.
- **Mutable 1.0 installs** get the same through `recupdate apply`, which installs the release's base and initramfs.
- **Rollback to 1.0** works. The 1.0 root ignores labels, and labels on `/var` do no harm. A later update from 1.0 relabels the new root, and `/var` by changed specs.
- **recab features of this design** (the copy marker, ignoring stamps in `compare`, the status fields) reach only new installs from a new ISO until topic 24's D5 puts recab in the base. Nothing that protects users depends on them. The security page gives the plain commands in the meantime.
- **AcornOS 1.0** gets the module enforcement and kexec off by the same update route. Its next kernel (republished with `SECURITY_SELINUX=n`) arrives in the same `boot.tar.zst`.
- **No update installed:** nothing changes. A reinstall from a new ISO gives the same result, because the first start labels.

## Verification

All of these run locally (`cargo xtask test <distro> <scenario>`, libvirt session domains). CI gains nothing heavier than what builds already check. No unit tests.

- **Build checks (every build):** `kconfig_dropped` now guards the pinned lines, for both variants. The builder's trailer check refuses an unsigned `.ko`. `kernel publish` refuses a private key in the package. The SELinux policy step fails without `policy.<N>`, with a store left in `var/lib/selinux`, or without `levitate` in the module list.
- **`module-signing` (new scenario, both distros, installed system):**
  - `/sys/module/module/parameters/sig_enforce` is `Y` and `/proc/sys/kernel/kexec_load_disabled` is `1`.
  - Fail-before check: the harness copies a shipped module with its signature trailer removed (computed on the host from the `module_signature` struct at the end of the file). `insmod` of the copy fails with "Key was rejected by service". On a current image the same step loads the module, so the check proves the change.
  - Reboot with `module.sig_enforce=0` added through the boot-injection path: the parameter is `N`, `kexec_load_disabled` is `0`, the stripped module loads, and `/proc/sys/kernel/tainted` shows the unsigned-module bit.
- **`selinux` (new scenario, LevitateOS, installed A/B):**
  - `getenforce` matches the image's mode.
  - `/.selinux-labels` and `/var/.selinux-labels/stamp` match the initramfs's label key and the policy hash.
  - `ps -eZ` shows `NetworkManager_t`, `cupsd_t`, `avahi_t`, `bluetooth_t`, `firewalld_t` and `xdm_t` for reclogin.
  - A user logged in through reclogin runs as `unconfined_t`.
  - `ls -Zd /var/home/<user> /tmp` gives `user_home_dir_t` and `tmp_t`.
  - A second boot of the same root prints no labelling message.
  - The run takes in the `login`, `desktop-boot` and `runtime` steps, a Recipe install that launches through Ginux, and a `recab copy` plus `boot-other`.
  - Lasting change: `recab copy`, `chroot /run/recab/other setsebool -P -N <bool> on`, `boot-other`. The boolean is on in the other root, and the running kernel's value did not change before the reboot.
  - `ausearch -m avc -ts boot` and `journalctl -k -b -g 'avc:'` give nothing outside `testing/install-tests/selinux-avc-allow.txt`, where each line names its reason.
- **`selinux-upgrade` (new scenario, LevitateOS):** install the 1.0 ISO, add files to a user home, update to the candidate release with the 1.0 recab, boot it. The console shows the labelling message. Stamps are written, home files are `user_home_t`, and the `selinux` checks pass. Then set a boolean as above, update again to a second candidate with a changed `file_contexts` spec, and boot: the boolean is still on, no `.recipe-new` is left under `/etc/selinux`, and the console shows a short changed-specs `/var` pass, not a full one. Then `boot-other` back: it boots without a `/var` pass and logs in. Finally `boot-other` to 1.0: it boots and logs in.
- **`selinux-mutable` (new scenario, LevitateOS, mutable install):** install, update with `recupdate apply`, boot. `ls -Zd /home/<user> /var/log` give the right types.
- **`selinux-override`:** boot with `enforcing=0` and check permissive. Boot with `selinux=0` and check `getenforce` is `Disabled`. In both cases the system starts and the user can log in.
- **Existing scenarios** (`test-installed-boot`, `other-root`, `login`, `desktop-boot`) run unchanged under the permissive and then the enforcing image. Ginux's root suites run once on an enforcing LevitateOS VM before N+1 (the 4% budget is measured there too).

## Owner decisions

- **D1.** AcornOS: no MAC policy in 1.x, and SELinux compiled out of its kernel, which means republishing the AcornOS kernel when the pin lands? *Recommended: yes. Say so in the release notes, and revisit when Alpine has a maintained policy.*
- **D2.** SELinux rollout: release N permissive, enforcing from N+1 once the `selinux` scenario is clean and you have used N without trouble? *Recommended: yes. Do not ship enforcing in the first release.*
- **D3.** Live media boots with `selinux=0`? *Recommended: yes. Nothing to confine on a passwordless live root, and it removes build-time labelling.*
- **D4.** reclogin runs in Fedora's `xdm_t` domain (labelled `xdm_exec_t`), and recab, recupdate and Recipe stay unconfined in 1.x? *Recommended: yes.*
- **D5.** The guest account mapped to SELinux `xguest_u` as phase 2, after topic 10's polkit fix? *Recommended: yes, in N+1 together with enforcing.*
- **D6.** With Secure Boot off: no lockdown by default, with `lockdown=integrity` documented as an opt-in? *Recommended: yes. Topic 12 owns lockdown under Secure Boot.*
- **D7.** Delete each published kernel's module signing key after upload, so no one can ever sign another module for it? *Recommended: yes. Out-of-tree modules use the user's MOK (topic 12) or the `module.sig_enforce=0` override.*
- **D8.** `semanage` and `audit2allow` (Python) in an optional `selinux-tools` recipe, not the base image? *Recommended: yes.*
- **D9.** Module signature enforcement on by default on both OSes, with the override `module.sig_enforce=0`, instead of `MODULE_SIG_FORCE`? *Recommended: yes.*
- **D10.** The SELinux store moves from `/var/lib/selinux` onto each root (`/etc/selinux`), and recinit rebuilds the policy when an update collided with local changes, so local booleans and modules survive updates? *Recommended: yes. The other choice, local changes lost at each update, would surprise users and leave an old binary policy behind.*
- **D11.** recinit also sets `kernel.kexec_load_disabled=1`, under the same `module.sig_enforce=0` override, instead of leaving kexec open or turning `CONFIG_KEXEC` off? *Recommended: yes. Nothing uses kexec, it reaches 1.0 with the initramfs, and it has an override.*

## Dependencies and size

- **Needs:** `03-security-update-process`. A signed update must exist to reach 1.0 systems, and the lock additions go in at a relock.
- **Needs:** `14-ab-rollback-robustness`. The one-time-boot fallback is the safety net for a root that does not start after labelling or under enforcing.
- **Works with:** `24-recab-contract-and-testing-hooks` (D5, recab in the base). Only the recab extras here wait for it. Nothing that protects users does.
- **Works with:** `12-uefi-boot-chain-and-secure-boot`. It owns lockdown under Secure Boot and the MOK keyring that out-of-tree modules need. This topic owns `sig_enforce` and `kexec_load_disabled` and stays consistent with its "MODULE_SIG_FORCE stays off".
- **Works with:** `10-guest-and-login-security` (`xguest_u`, D5) and `11-live-media-hardening` (`selinux=0` on live media).
- **Unblocks:** the NVIDIA recipe (REC-26) gets a defined module-signing story. The release-notes work (LEV-16) gets the security facts to state.

**Size:** module enforcement, kexec off and key hygiene are **S**. SELinux on LevitateOS (packages, policy step with the store move, `levitate.cil`, the recinit label passes for A/B and mutable, the changed-specs pass, five scenarios, one permissive release) is **L**. Overall **L**.

## Review response

- (major) SELinux `=y` pins in `_shared` plus `=n` in AcornOS break `kconfig_dropped`: **accepted.** Confirmed at `pipeline/kernel.rs:273-285` and `metadata.rhai:117-139`. The SELinux pins moved to `levitate/kconfig` (C7). The note now says the AcornOS prebuilt kernel must be republished (C7, D1).
- (major) The A/B way to make lasting SELinux changes finds no store and would reload the live policy: **accepted.** Confirmed: `recab copy` skips `/var` (`inventory.rs:21-29`), and the store is in `/var/lib/selinux` in the payload. The build now moves the store to `/etc/selinux` with `store-root` (C1). The documented commands use `-N` and `-n` (C2). Found on the way: Recipe keeps edited `/etc` files (`system.rs:658-665`), so an update would keep an old `policy.<N>`. recinit now rebuilds with `semodule -n -B` when `.recipe-new` files appear (C3 step 1, D10).
- (major) The full `setfiles -F` of `/var` on every policy change is slow, repeats on A/B switches and wipes labels: **accepted.** The full pass runs once, with no `-F`. Later passes relabel only the changed specs, as `fixfiles -C` does. They run only on the first start of a newly written root, never on a restart or on a return to an older root (C3, option 12).
- (minor) Mutable installs never label `/var`: **accepted.** Confirmed at `init_installed.template:146-170`. C3 now defines the mutable case: the `/var` pass covers the root's own `/var`, `/home` and `/root`. New scenario `selinux-mutable`.
- (minor) tmpfs and bind mounts made before the policy loads get generic labels: **accepted in part.** `/tmp` gets a `z /tmp` tmpfiles line (C2). `/run` is relabelled by systemd. `/home` and `/root` are bind mounts that carry the `/var` pass's labels (`init_installed.template:179-182`), so they need nothing. Any denial left is listed as an expected permissive-phase finding (C6). The `selinux` scenario checks `/tmp` is `tmp_t`.
- (minor) `audit=1` is not on installed systems: **accepted.** Confirmed: `shared_tokens` is used only by the medium's entries (`release.rs:57-68`). The text is corrected (Problem, C6). Early denials go to the kernel log. The scenario and the denial count read both `ausearch` and `journalctl -k`. No new boot option is added, because it would not reach 1.0 entries.
- (minor) The "what it buys" text ignores kexec and hibernation: **accepted.** Confirmed `CONFIG_KEXEC=y` and `CONFIG_HIBERNATION=y`. recinit now also sets the one-way `kexec_load_disabled`, under the same override (A2, D11). The text names kexec and hibernation. Hibernation is not reachable by default (no `resume=`, no swap).
- (minor) The `.ko` check in `bundle_mismatch` slows the readiness probe and may fail on binary data: **accepted.** The check moved to Rust in `pipeline/kernel.rs` `install` and `check_kernel_installed`, and to `kernel publish`. Readiness stays as it is (A3).
- (minor) The fallback policy build runs target binaries on the host; use chroot: **accepted in part.** The build domain has no `chroot` (`fedora-rpm-package-effects.rhai:102`). The step now runs the tree's own tools through the tree's loader and libraries, as `ca_trust` does (`:150`, `root-effects.rhai:49-50`). EL10's payload already carries `policy.<N>` (`rpm -ql selinux-policy-targeted`), so the fallback is expected to stay unused. The step checks.
- (brief rule) recab ships outside `base.tar.zst`: **taken in.** The earlier design relied on recab writing `/.selinux-relabel` after `update`. The 1.0 recab never would, and mutable installs have no recab. The trigger is now the initramfs's label key, which every release delivers (C3, option 11). The recab extras are marked as new-installs-only until topic 24 D5.
