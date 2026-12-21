# EmberOS 1.2 serial 3 — hardware, firmware and server-platform audit (auditor 19)

- Scope: server hardware assumptions; NIC/storage drivers in kernel config and shipped modules;
  firmware packages; microcode; ACPI/PCIe/NVMe/SATA/RAID; bonding/VLAN/bridge; IPMI/BMC;
  watchdog; ECC/RAS; kernel line/LTS; suspend/hibernation; kexec; crash dump; serial console;
  UEFI/ESP; Secure Boot; hardware-checklist adequacy; missing records; VM-only test limits.
- Date: 2026-12-21. Target: `LevitateOS/lev-wt/final` @ 4daac15f; release built from c0f734b9
  (`emberos-3` in `.artifacts/releases-cache/emberos-3/`, local run
  `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`).
- Method: read `distro/variants/ember/distro.toml`, `distro/variants/ember/kconfig`,
  `distro/variants/_shared/kconfig`, `testing/hardware/*`, gate code; inspected shipped artifacts
  read-only: built kernel `.config` (`.artifacts/kernel/ember/6.18.70-ember/build/.config`,
  line-cited below; its bundle `boot/vmlinuz` sha256 `ff8201af…686c9` is byte-identical to the
  shipped release `boot/vmlinuz`, so the config *is* the shipped kernel's), `modules.builtin` /
  `modules.dep` walked out of `filesystem.erofs` with `dump.erofs`, and the live/installed
  initramfs cpio listings. No builds or VM runs.

## Findings

### EMBER-HW-1 — Whole classes of server storage controllers (and all SAN boot) are not in the kernel at all
- Severity: **High** · Confidence: confirmed-by-artifact
- Evidence: built `.config` (shipped kernel, above): `# CONFIG_SCSI_HPSA is not set` (line 2309),
  `# CONFIG_SCSI_AACRAID is not set` (2313), plus `SCSI_ARCMSR`, `SCSI_PM8001`, `SCSI_MVUMI`,
  `SCSI_STEX`, `SCSI_ISCI`, `SCSI_AIC94XX`, `BE2ISCSI` all not set; `# CONFIG_SCSI_FC_ATTRS is not set`,
  `# CONFIG_ISCSI_TCP is not set` (2195 area), `# CONFIG_NVME_TCP is not set`,
  `# CONFIG_NVME_FC is not set`, `# CONFIG_DM_MULTIPATH is not set` (2488), `# CONFIG_TARGET_CORE is not set`,
  `# CONFIG_INFINIBAND is not set`. The shipped module tree confirms it: of `drivers/scsi/` only
  `megaraid_sas`, `mpt3sas`, `smartpqi` (all built-in) plus virtio/hv/vmware exist — no aacraid,
  hpsa, arcmsr, pm8001, lpfc or qla2xxx anywhere in `modules.builtin`+`.ko` list (589 modules).
  Root cause: `distro/builder/os-recipes/linux-compile.rhai:55-58` starts from `x86_64_defconfig`
  and `distro/variants/_shared/kconfig:1018-1023` adds only VMD/MPT3SAS/MEGARAID_SAS/SMARTPQI as
  built-ins ("the initramfs loads no driver for these").
- Impact: a Dell PERC on an `aacraid` card (H700/H710/H720/H730 class) or an HPE Smart Array on
  `hpsa` presents no disk to the installer or the installed system — install is impossible, not
  degraded. FC/iSCSI/NVMe-oF SAN-booted servers likewise. `testing/hardware/machines.toml:20-28`
  requires only "NVMe or SATA" machines, so even a completed hardware gate would never catch this.
- Fix: enable as built-ins (they must be `=y`, or in the initramfs module lists — see HW-4):
  `SCSI_HPSA`, `SCSI_AACRAID`, `SCSI_ARCMSR`, `SCSI_PM8001`, `SCSI_MVUMI`, `SCSI_STEX`, plus
  `SCSI_FC_ATTRS`+`LPFCDV`/`SCSI_QLA_FC`, `ISCSI_TCP`/`ISCSI_BOOT_SYSFS`, `NVME_TCP/RDMA/FC`,
  `DM_MULTIPATH` with multipath-tools — or publish an explicit supported-controller list and test
  one aacraid and one hpsa machine.

### EMBER-HW-2 — Hardware records are missing (disclosed), and the gate that was waived would not prove much anyway
- Severity: **Medium** · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: `testing/hardware/machines.toml:20-28` requires `intel-server` and `amd-server` for
  ember; `testing/verification/hardware/` does not exist in the checkout (`find testing/verification
  -type f` → only `README.md`). The signed `release.json` honestly records it:
  `"verification.hardware": {"records": "missing", "machines": ["intel-server","amd-server"], …}`
  (`.artifacts/releases-cache/emberos-3/release.json`), and `limits.json:431-447`
  (`hardware-unverified`) / `:68-101` (`vm-only`) disclose it — so the waiver itself is not the
  finding. The mitigation is missing: `xtask/src/tasks/gate.rs:3148-3165` (`hardware_check`)
  validates only lines *present* in a filled record — it never compares them against
  `testing/hardware/checklist.md`, so a record that deletes the hard lines passes; `r == "n/a"`
  passes with no note (the "(why)" in checklist.md:8-9 is unenforced; `record_hardware` at
  gate.rs:3272-3282 likewise checks only present lines). A relock needs only the "Boot and login"
  section (`RELOCK_SECTION`, gate.rs:93, 3112-3141) — for Ember that is the generic section
  (checklist.md:16-21, including a desktop line), **not** the EmberOS section (63-79).
- Impact: when `--allow-missing-hardware` is dropped next release, "hardware: complete" can be
  achieved with a hollow record. The gate report also still says `"passed": true` with
  `"gate": "pass"` in the signed release.json, so casual readers see a pass.
- Fix: `hardware_check` must diff record lines against the template (same sections/texts) and
  require a non-empty note after `[n/a]`; relock for ember should require the EmberOS section, not
  "Boot and login".

### EMBER-HW-3 — The Ember hardware checklist and collector do not cover the server platform
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence: Ember section is 15 lines (`testing/hardware/checklist.md:63-79`): USB boot, A/B
  install, console+SSH login, one wired Ethernet via NetworkManager, firewalld/recweb, recmcp,
  restic, audit/lockout/sshd hardening, sig_enforce/kexec/lockdown, update, recab, power-loss.
  Absent: which storage/NIC actually bound (the line never names NVMe vs SATA vs RAID — a machine
  description in machines.toml:22,27 allows either), microcode revision vs `0x0`, EDAC/RAS error
  reporting, IPMI/BMC presence and SEL, hardware watchdog petting, serial/SOL login, bonding/VLAN,
  dual-NIC, `dmesg` firmware-load failures as a pass criterion, TPM, Secure Boot state.
  `testing/hardware/collect.sh:43-49` does capture first `microcode` line and vulnerabilities and
  `:51-55` PCI drivers (partial mitigation), but it never reads storage devices/models, EDAC sysfs,
  `/dev/ipmi0`, `/dev/watchdog*`, serial ports, NUMA topology, or `SecureBoot` efivar
  (`:39-41` records only "UEFI" vs not), and the checklist sets no criterion for the data it does
  collect. Generic Sound/Wi-Fi/Bluetooth/Power sections (checklist.md:23-44) force Ember records
  into `[n/a]` noise that HW-2's gate accepts unchecked.
- Impact: even a perfect pair of records on the two named machines cannot distinguish "works on a
  desktop-class board with SATA" from "works on a server", and proves nothing about BMC, RAS or
  watchdog behaviour — the things that differ between a PC and a server.
- Fix: add Ember lines: storage controller+model+driver from collector output (pass = expected
  driver bound, no failed firmware loads in `dmesg`), NIC model/driver/firmware, microcode revision
  non-zero and matching the bundled archive, `edac` MC present or GHES errors delivered to journal,
  `ipmitool mc info`/SEL read (once tooling exists, HW-5), watchdog device present and petted,
  serial login on ttyS0, bond+VLAN smoke test, SecureBoot efivar value recorded.

### EMBER-HW-4 — Root on software RAID or LVM cannot boot: the installed initramfs has no md/LVM assembly
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence: `tools/recinit/src/modules.rs:44-51` — installed initramfs carries only
  `INSTALL_STORAGE_MODULES` (:59-92: virtio, scsi, nvme, ahci, ata_piix, usb-storage, ext4/vfat) and
  explicitly "No LVM/xfs/btrfs modules: nothing in the initramfs or the installer uses them";
  shipped `initramfs-installed.img` contains exactly 9 `.ko` files (LUKS keyboards) and no
  md/lvm/dm-raid binaries (rootfs tools are only blkid/e2fsck/cryptsetup, `tools/recinit/src/install.rs`
  `ROOTFS_TOOLS`). The init finds root by PARTUUID tag and mounts it directly
  (`templates/init_installed.template`, `find_device`/`root=` handling). Yet the server set ships
  mdadm/lvm2 (`recipes/filesystems.rhai:46` emberos packages) and the kernel has `MD_RAID0/1/10/456=y`
  (`_shared/kconfig:149-153`), `DM_RAID=m` in the shipped modules.
- Impact: the natural server layout — RAID1 root, or root on LVM — installed by hand becomes
  unbootable (initramfs cannot assemble the array/volume, drops to emergency shell). Nothing in the
  ember docs or release notes says root must be a plain partition on a (hardware-)virtual disk.
- Fix: either add md/lvm assembly to the installed initramfs (modules + `mdadm --assemble --scan` /
  `vgchange`, as dracut does) and a gate scenario, or document "root on md/LVM is unsupported" in
  the ember limits and file a checklist line that root is a single partition.

### EMBER-HW-5 — No BMC/IPMI userspace: kernel modules exist, nothing can talk to the BMC
- Severity: **Medium** · Confidence: confirmed-by-artifact
- Evidence: `_shared/kconfig:686-692` sets `IPMI_HANDLER/SI/SSIF/WATCHDOG/POWEROFF=m` and the shipped
  tree has all six `ipmi_*.ko.zst`. But the base lock (169 packages,
  `distro/builder/os-recipes/sources/ember-rpm-lock.rhai`) and every server recipe contain no
  `ipmitool`/`freeipmi` (grep of locks + `recipes/*.rhai`/`*.pins`: no hits), the shipped rootfs has
  no `/usr/bin/ipmitool`, and `/usr/lib/modules-load.d/` in the shipped image is empty — nothing
  explicitly loads `ipmi_si`/`ipmi_ssif` at boot. No checklist line and no collector probe (HW-3).
- Impact: the host cannot read the System Event Log, FRU/sensor data, or chassis power state, cannot
  set the BMC watchdog, and an agent (recmcp) administering the box is blind to hardware health —
  for a server OS whose premise is agent administration, the BMC is the safety net and it is
  unreachable from inside.
- Fix: add `ipmitool` (or freeipmi) to the base or the `filesystems`/`network` server group, add
  `ipmi_si`/`ipmi_ssif` to a modules-load.d drop-in, and add collector/checklist lines
  (`ipmitool mc info`, SEL empty/readable).

### EMBER-HW-6 — No automatic hang recovery: hardware watchdog never armed, lockup detectors do not panic
- Severity: **Medium** · Confidence: confirmed-by-artifact
- Evidence: shipped `/usr/lib/systemd/system.conf` in `filesystem.erofs` still has
  `#RuntimeWatchdogSec=off`; no `system.conf.d` drop-in exists in the image (enumerated:
  `/usr/lib/systemd/system.conf.d` absent, modules-load.d empty). `ITCO_WDT=m`, `SP5100_TCO=m`,
  `IPMI_WATCHDOG=m` (`_shared/kconfig:691-695`; built `.config` same) with nothing loading or
  petting them. Built config: `CONFIG_BOOTPARAM_SOFTLOCKUP_PANIC`/`HARDLOCKUP_PANIC` not set
  (.config:8438), `CONFIG_PANIC_TIMEOUT=0` (8435) — detectors in `_shared/kconfig:657-661` only log;
  the installed entries' `panic=10` (`tools/recab/src/entry.rs:17`) applies only after an actual panic.
- Impact: a deadlocked/hung unattended server stays hung until a human or BMC watchdog (unconfigured,
  HW-5) intervenes. Softdog is built-in but systemd will not pet a watchdog nobody opened.
- Fix: ship `system.conf.d` drop-in `RuntimeWatchdogSec=…` (+ pre-timeout governor action),
  modules-load for the platform watchdog, and a checklist line: trigger a hang in a VM with softdog
  and on hardware with iTCO/IPMI and observe a reset.

### EMBER-HW-7 — Intel ECC is unreported: no Intel EDAC driver in the shipped kernel, no RAS userspace
- Severity: **Medium** · Confidence: confirmed-by-artifact
- Evidence: built `.config:6200-6201`: `# CONFIG_EDAC_SKX is not set`, `# CONFIG_EDAC_I10NM is not set`
  (also `EDAC_PND2` unset). Shipped EDAC modules are only `amd64_edac.ko.zst`, `edac_mce_amd.ko.zst`
  (`=m`, `_shared/kconfig:700-701`) + built-in `edac_core`/`ghes_edac`; AMD RAS
  (`amd_atl`, `fmpm`) present as modules. No `rasdaemon`/`mcelog` in base lock or server recipes.
  `ACPI_APEI=y`/`GHES=y`/`EDAC_GHES=y` (`_shared/kconfig:759-761`) is the only Intel path.
- Impact: on Intel servers (one of the two required machines, machines.toml:22) there is no
  `mc` device in EDAC sysfs, no per-DIMM corrected-error counts, and no daemon collecting/
  decoding MCE/GHES records beyond raw kernel log lines — failing DIMMs are discovered by
  catastrophic failure. AMD side depends on untested `=m` autoload.
- Fix: `CONFIG_EDAC_SKX=y/m` and `EDAC_I10NM=y/m` (plus `EDAC_PND2` if desired), add `rasdaemon`
  to the server set, checklist line requiring `/sys/devices/system/edac/mc` (or documented GHES
  delivery) on both machines.

### EMBER-HW-8 — Every gate cell runs one virtio device profile; the server-relevant paths are never exercised, even in a VM
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence: `tools/recqemu/src/libvirt.rs:129` q35 + OVMF pflash `secure='no'` (:132);
  disks are virtio-blk `vda` (:193) and virtio-scsi CD-ROM (:161-176) — no NVMe, AHCI/SATA or USB
  device exists in the domain at all; NIC is virtio-net over passt user networking (:210-218),
  serial is a unix socket at `<target port='0'/>` (:221-235), video virtio (:240). CPU is
  `host-passthrough` (:154), so guest microcode loading is a no-op in the very tests that pass.
  Release-level gate report `20261221T092554Z-c0f734b9508b`: 34 cells (33 pass + 1 cached), all on
  this profile; `testing/gate.toml` lists no NVMe/AHCI/BMC/watchdog/EDAC scenario for any distro.
- Impact: "tested" in the release notes (`docs/website/src/releases/emberos-1.2.json:59-110`,
  tested_source "runs") means tested on virtio only. Built-in NVMe/AHCI drivers (HW-1's neighbours)
  have literally never run in the project's own harness, although QEMU/libvirt can emulate `nvme`
  and `sata` devices trivially. The vm-only disclosure (`limits.json:77`) does not say this.
- Fix: add a gate variant/domain option attaching the install disk as NVMe (and one as AHCI) and a
  USB-stick boot cell; record device profile in each cell's evidence string.

### EMBER-HW-9 — LUKS is preselected for a headless server, with no TPM or network unlock to survive a reboot
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence: installer defaults `encrypt: true` (`tools/tui/apps/install/disk-plan/src/machine.ts:29,79`)
  for every variant. There is no TPM unlock anywhere: `rg -i "tpm|clevis"` over
  `tools/recpart/src tools/recinit/src tools/recstrap/src` returns nothing; the LUKS prompt is the
  console passphrase prompt in `init_installed.template` (`open_luks`/`ask_passphrase`). Kernel TPM
  drivers are built in (shipped `modules.builtin`: tpm/tpm_tis/tpm_crb) but `tpm2-tools` is in no
  lock, and the VM domain has no TPM element (libvirt.rs devices, :160-241). The encryption page
  frames the choice for a "lost or stolen computer" (disk-plan `pages.tsx:361`).
- Impact: a datacenter EmberOS installed with the default will wait at a passphrase prompt after
  every update-reboot and power event — on a server whose console may be a BMC SOL session nobody
  is watching. The operator can deselect encryption, but the default points the wrong way for this
  variant and no unlock alternative is offered.
- Fix: default encryption off for `desktop = "none"` variants (or bind LUKS to TPM2 with a
  passphrase fallback slot), and disclose the unattended-reboot consequence next to the choice.

### EMBER-HW-10 — Secure Boot off (accurately disclosed) still means a default-configured server will not boot, and there is no signed path
- Severity: **Medium** · Confidence: confirmed-by-artifact
- Evidence: `limits.json:343-355` (`secure-boot-off`) and `emberos-1.2.json:34` ("Boot … with Secure
  Boot disabled") are accurate: base carries `systemd-boot-unsigned` (`distro.toml:122`, lock
  `systemd-boot-unsigned-257-33.el10.rocky`), the UKI signing in `distro/builder/src/release.rs:339-342,
  535-569` is env-gated and was not used for this release, and no shim/MOK tooling ships (no
  `shim`/`mokutil`/`efibootmgr` in the 169-package base lock; recboot writes efivars directly,
  `tools/recboot/src/vars.rs`). Undisclosed consequence: new Dell/HPE/Lenovo servers commonly ship
  Secure Boot enabled, so both ISO and installed system refuse to start until firmware is changed
  via BMC KVM — and the ESP boot entries that carry the mitigation flags are plain files on an
  unprotected ESP (`editor 0` in loader.conf, `tools/recab/src/entry.rs:400`, stops menu editing,
  not offline ESP edits), so `lockdown=integrity`/`module.sig_enforce` are removable by anyone with
  disk access.
- Fix: sign UKIs + systemd-boot for the release (the plumbing exists) or ship a shim+MOK flow;
  until then state on the ember page that Secure Boot must be disabled in firmware, including on
  BMC-managed machines.

### EMBER-HW-11 — PCIe error reporting, SR-IOV and NIC teaming are off in the shipped kernel
- Severity: **Low** · Confidence: confirmed-by-artifact
- Evidence: built `.config:1928` `# CONFIG_PCIEAER is not set`, `:1943` `# CONFIG_PCI_IOV is not set`,
  `:2529` `# CONFIG_NET_TEAM is not set` (bonding/vlan/bridge/macvlan/vxlan/wireguard are `=m` and
  shipped as modules — verified in module list; NetworkManager comes from the server recipe,
  `recipes/network.rhai:50,64`). Nothing in `_shared/kconfig` enables AER/DPC or IOV.
- Impact: PCIe correctable/vital-product errors from NICs and NVMe devices surface only if firmware
  forwards them via APEI/GHES; SR-IOV VFs (common for VM NIC assignment on servers, and the
  `igbvf/ixgbevf/i40evf` drivers are built in) cannot be created; NM `team` connections cannot work
  (bond can). Bonding/VLAN/LACP/jumbos have no gate scenario (HW-8) and no checklist line beyond
  single-link-up (checklist.md:68).
- Fix: `CONFIG_PCIEAER=y` (+`PCIE_DPC`), `CONFIG_PCI_IOV=y`; decide team-or-bond and document/test
  that one path with a two-NIC VM or hardware checklist line.

### EMBER-HW-12 — Suspend remains enabled on the server; only hibernation is turned off
- Severity: **Low** · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: built kernel `CONFIG_SUSPEND=y` (.config:568), `CONFIG_HIBERNATION=y` (:571) — neither
  is mentioned in `_shared/kconfig`. Installed policy disables only hibernation variants and keeps
  the rest: `distro/builder/os-recipes/installed-system.rhai:410-418` ("Suspend and lid close keep
  their defaults (suspend)", writes only `AllowHibernation=no` etc. to `sleep.conf.d`). Shipped
  `/usr/lib/systemd/logind.conf` defaults confirm `#HandleSuspendKey=suspend`,
  `#HandleLidSwitch=suspend`. No ember suspend scenario exists (`testing/gate.toml` suspend-lock is
  `distro = ["levitate","acorn"]`), and the checklist's suspend lines are laptop-framed
  (checklist.md:34-39) with no Ember line.
- Impact: a tower/server that receives a sleep-button ACPI event, lid-switch signal or local
  `systemctl suspend` goes to sleep unattended; resume on real server firmware (BMC watchdog,
  HW-6, running) is untested. Rack servers are mostly immune (no lid, power key = poweroff by
  default), hence Low.
- Fix: for `desktop = "none"` write `AllowSuspend=no` (and `HandleLidSwitch=ignore`) in the same
  sleep.conf.d drop-in; the hibernation rationale (initramfs cannot resume) is already correct.

### EMBER-HW-13 — Crash capture is impossible: kexec is disabled at boot and no crashkernel/kdump payload exists
- Severity: **Low** · Confidence: confirmed-by-code
- Evidence: kernel has `CONFIG_KEXEC=y`, `CONFIG_CRASH_DUMP=y` (.config:314,317) but both init
  templates set `kexec_load_disabled=1` before anything else can load a capture kernel
  (`tools/recinit/templates/init_installed.template:261-276`, same in `init_tiny.template:52-68`;
  failure is a warning only). `rg "crashkernel"` over the repo finds no boot entry or doc adding a
  reservation; no `kexec-tools`/`makedumpfile` in base lock or server recipes. Installed entries
  carry `panic=10` (`entry.rs:17`), so a panic reboots in 10 s with no vmcore; only `pstore`
  (built-in) + `efi-pstore=m` survive.
- Impact: the first real-server kernel panic is undebuggable remotely — exactly when a headless
  box needs it most. This is a deliberate trade for the kexec hardening (stated in
  `emberos-1.2.json:14`), but the trade is not spelled out: "kexec disabled" is presented purely
  as a gain.
- Fix: either accept and document "no crash dumps; panic reboots after 10 s", or reserve
  `crashkernel=` and load a signed capture kernel from the initramfs before disabling kexec_load.

### EMBER-HW-14 — Serial console is hard-coded to ttyS0 @ 115200; other BMC SOL ports get nothing
- Severity: **Low** · Confidence: confirmed-by-code
- Evidence: live cmdline is `console=ttyS0,115200n8 console=tty0` (`distro/builder/src/release.rs:69-76`,
  `SERIAL_CONSOLE` in `tools/recinit/src/live.rs:169` — explicitly "which a libvirt domain's
  `<target port='0'/>` is"). The install helper propagates exactly that pair to installed entries
  (`tools/tui/apps/install/boot-setup/src/domain/boot.ts:95-102`); manual installs get serial only
  if the operator adds `--options "console=ttyS0,115200n8 console=tty0"` (docs
  `06-installation-boot.ts`, accurate). Installed systemd serial-getty then works via the getty
  generator (`installed-system.rhai:140-153` deliberately does not link it). 8250/8250_pci are
  built-in (shipped `modules.builtin`). No ttyS1/console-port choice, no serial line in the Ember
  checklist (63-79), and quiet boot (`loglevel=3`, `entry.rs:23`) means SOL shows little by default.
- Impact: servers whose BMC SOL is COM2/ttyS1 (a real platform variation) get no console at all
  from a default install, and LUKS prompts (HW-9) follow the same cmdline. Helper-path installs on
  ttyS0 machines are fine — hence Low, not Medium.
- Fix: offer the serial port(s) present in the live system (ttyS0..ttyS3) in boot-setup and add a
  checklist line "log in on the serial console".

### EMBER-HW-15 — Kernel is capped at 256 CPUs; high-core-count servers are silently truncated
- Severity: **Low** · Confidence: confirmed-by-code / needs-hardware
- Evidence: `_shared/kconfig:20` `CONFIG_NR_CPUS=256`; built `.config:419` `CONFIG_NR_CPUS=256`
  (range end 512). The shared config is desktop-tuned throughout (`_shared/kconfig:12-26`:
  full preemption, HZ1000, "snappy desktop"), inherited wholesale by ember except GPU drivers
  (`distro/variants/ember/kconfig:11-24`).
- Impact: a dual-socket EPYC/Xeon platform with >256 threads (e.g. 2×128-core) boots with CPUs
  offline and no warning in any checklist/collector output (`collect.sh:46` counts online cpus but
  nothing compares it to the machine's total). Throughput also pays the documented ~2–3% preemption
  cost (`_shared/kconfig:23-24`) — a poor default trade for a throughput server, though latency
  sensitive workloads may prefer it.
- Fix: raise `NR_CPUS` to the range end (512) or drop the line for ember; add a collector line for
  offline CPUs (`lscpu`/present-vs-online) so a record on a big machine would catch truncation.

### EMBER-HW-16 — Microcode reaches the machine only inside a full release, and Broadwell-EP/EX is excluded entirely
- Severity: **Low** · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: early microcode works (see Verified), but late loading is off
  (`.config:448` `# CONFIG_MICROCODE_LATE_LOADING is not set`; builder comment
  `distro/builder/src/microcode.rs:3-5`), the raw blobs are deleted from the published rootfs
  (`microcode.rs:70-92`; shipped `/usr/lib/firmware/{intel,amd}-ucode` absent, only caveat
  config/readmes remain under `/usr/share/microcode_ctl/`), and `microcode_ctl`'s own update path
  therefore has nothing to load from on an installed system. The Intel 06-4f-01 (Broadwell-EP/EX —
  Xeon E5 v3/v4) set is deliberately left out (`microcode.rs:104-112`): Rocky ships it off because
  an update can hang that model. No release-note or limits entry mentions either fact.
- Impact: a microcode security fix (the urgent class) cannot be applied to a running EmberOS
  machine except by a whole signed release (monthly cadence, `docs/support-policy.md:13,21`), and
  Broadwell-EP servers never receive early updates at all. Both are defensible engineering choices
  that are currently invisible to operators choosing hardware.
- Fix: document both in the ember limits; for 06-4f-01 either keep the exclusion with an explicit
  "E5 v3/v4 unsupported for microcode updates" hardware note, or take Rocky's force-enable path
  after testing one such machine.

### EMBER-HW-17 — Server dataplane tooling gaps: no nvme-cli, no fwupd route, no sensor readers
- Severity: **Low** · Confidence: confirmed-by-artifact
- Evidence: base lock (169 pkgs listed in evidence for HW-5) has `smartmontools` (shipped
  `/usr/sbin/smartctl`, `distro.toml:139`) and `hdparm` (`distro.toml:131`) but no `nvme-cli`
  (no `/usr/sbin/nvme` in shipped rootfs), no `lm_sensors`/`sensors`, no `dmidecode`. The only
  fwupd recipe is AcornOS-only (`recipes/firmware-updates.rhai` — `systems: ["acornos"]`,
  musl/Alpine pins). Firmware in the base is Rocky's `linux-firmware-20261111-26.1.el10_3`
  (lock line for `linux-firmware`), refreshed only on relock.
- Impact: operators cannot inspect NVMe firmware/format namespaces, read fan/temp sensors except
  via raw hwmon sysfs, or apply LVFS firmware updates to NICs/docks; a misbehaving NVMe firmware
  bug is undiagnosable beyond `smartctl`. NICs whose firmware *is* in linux-firmware (bnx2/bnx2x/qed,
  ice DDP — verified present) are fine as shipped.
- Fix: add `nvme-cli` and `lm_sensors` to the base or server set; provide an ember fwupd recipe
  (Rocky pkgs) or state "firmware updates are BMC/vendor-only" in the docs.

### EMBER-HW-18 (Info) — "Server-only configuration" is overstated: the full desktop/laptop driver stack ships
- Severity: **Info** · Confidence: confirmed-by-artifact
- Evidence: `emberos-1.2.json:14` claims "the server-only configuration that omits desktop GPU
  drivers". The ember overlay (`distro/variants/ember/kconfig:11-24`) drops only i915/xe/amdgpu/
  radeon/nouveau. The shared config the shipped kernel is built from keeps Wi-Fi (iwlwifi, ath10k/
  11k/12k, rtw, brcmfm), Bluetooth, HDA/SOF audio, Thunderbolt/USB4, laptop platform drivers
  (ThinkPad/HP/Dell/Framework/Surface), touchpads — 589 shipped modules total (counted from
  `modules.builtin` + `.ko` walk of the release `filesystem.erofs`). Module-signature enforcement
  (HW-verified below) limits the exposure, and keeping ast/mgag200 for BMC consoles is correct.
- Impact: larger attack surface and module-load audit noise on a headless server; also means
  "no WiFi stack" in the distro contract (`distro.toml:127-130`, NetworkManager-wifi absent) is a
  userspace statement — the kernel Wi-Fi drivers are present and loadable by root.
- Fix: either trim the shared config per-variant or soften the wording to "desktop GPU drivers
  omitted".

## Verified correct

- **Early microcode actually ships, both vendors, enforced at build.** Shipped
  `microcode.img` and both initramfs images begin with an uncompressed cpio prefix
  (`kernel/x86/microcode/AuthenticAMD.bin` 304,866 B, `GenuineIntel.bin` 18,317,312 B — parsed
  from the artifact); the builder fails the release if either vendor is missing
  (`distro/builder/src/microcode.rs:149-173`, `distro/builder/src/release.rs:265-277`) and takes
  the blobs from `microcode_ctl` + `amd-ucode-firmware` (`distro.toml:169-171`).
- **Boot-critical storage/NIC drivers are built-in where it matters most.** Built config + shipped
  `modules.builtin`: NVMe core/host `y` (also `NVME_MULTIPATH=y`), AHCI/libahci `y`, Intel VMD `y`,
  `MEGARAID_SAS/SCSI_MPT3SAS/SCSI_SMARTPQI=y` (`_shared/kconfig:1018-1023`), virtio block/scsi `y`;
  Intel NICs `e1000e/igb/igc/ixgbe/i40e/ice` built-in, `r8169` built-in. Modular Broadcom
  (bnx2/bnx2x/bnxt/tg3), Mellanox (mlx4/mlx5-core) and Chelsio drivers ship as signed `.ko.zst`
  with their firmware files in the rootfs (bnx2/bnx2x/qed present; mlx/bnxt firmware is
  device-resident) — they load post-boot via udev; they are simply untested (HW-8).
- **Firmware package is real and current-ish.** `linux-firmware` + `-whence` from Rocky 10.3
  (lock `linux-firmware-20261111-26.1.el10_3`): 1,687 files counted in shipped `/usr/lib/firmware`,
  including `intel/ice/ddp*` packages, `bnx2x`/`qed` init values; `FW_LOADER_COMPRESS_XZ/ZSTD=y`
  (`_shared/kconfig:732-734`) matches Rocky's `.xz` layout.
- **Kernel line pin is exact and reproducible.** `distro.toml:39` `kernel_line = "lts"` matches
  `distro/builder/os-recipes/kernel/metadata.rhai:23-27` (ember → 6.18.70, sha256 pinned);
  release builds verify the kconfig survived `olddefconfig` (`linux-compile.rhai:44-61`) and the
  shipped vmlinuz hash equals the built bundle's (evidence in Method).
- **ACPI/NUMA basics are server-sane.** Built config: `NUMA=y`, `AMD_NUMA`, `X86_64_ACPI_NUMA`,
  `SCHED_MC/SMT`, `X86_INTEL_PSTATE`/`X86_AMD_PSTATE` (mode 3), `INTEL_IDLE`, `ACPI_APEI/GHES`,
  `X86_MCE` Intel+AMD, `MEMORY_FAILURE`/`HWPOISON` (`_shared/kconfig:663-665`), `ACPI_HOTPLUG_CPU`.
- **UEFI/ESP handling is the strongest part.** Hybrid-GPT ISO (`tools/reciso/src/iso.rs:118`
  `-isohybrid-gpt-basdat`; `file` on the shipped ISO: bootable DOS/MBR) flashes to USB with dd;
  installer writes a firmware boot entry via efivars and a fallback `EFI/BOOT/BOOTX64.EFI` copy
  only when absent/ours (`tools/recboot/src/loader.rs:293-295,465-480`, `firmware.rs`), and the
  `shared-esp-foreign-fallback` scenario passed for ember in the release gate.
- **Bond/VLAN/bridge plumbing exists.** `BONDING/VLAN_8021Q/BRIDGE/MACVLAN/IPVLAN/VXLAN/WIREGUARD`
  modules ship (`_shared/kconfig:268-269,814-820`), NetworkManager is enabled by the server
  `network` recipe (`recipes/network.rhai:46-64`), firewalld public zone correctly leaves 9090
  closed (`recipes/firewall.rhai:50,56-68`). Untested ≠ absent.
- **Kexec-off + signed modules + lockdown are implemented as described** (with the physical-access
  caveat in HW-10): both init templates set `sig_enforce=1` and `kexec_load_disabled=1` unless
  `module.sig_enforce=0` is on the cmdline (`init_installed.template:261-276`); headless installs
  default to `lockdown=integrity` + `audit=1` (`tools/recstrap/src/bin/recsetup/plan.rs:921-942`);
  built config has `MODULE_SIG_ALL=y` (`.config` `CONFIG_MODULE_SIG_ALL=y`).
- **Hibernation disable is deliberate and consistent** with the initramfs having no resume path
  (`installed-system.rhai:410-418`); zram swap (≤8 GiB, priority 100) is configured as pressure
  relief only (`:486-500`, `distro.toml:117`).
- **Disclosure of the big limits is accurate.** `release.json` `verification.hardware.records:
  "missing"` with reason, `limits.json` `vm-only`/`hardware-unverified`/`secure-boot-off`/
  `uefi-only` texts, and `emberos-1.2.json:34,47-57` all match the artifacts inspected. The
  findings above are the undisclosed consequences and missing mitigations, not repeats.

## Bottom line

On a plain SATA/NVMe disk behind a MegaRAID/HBA SmartRAID or an Intel-NIC server, EmberOS 1.2 is
plausibly installable — that path is built-in-driver-complete and the ESP/microcode work is solid.
But as a *server* release it is not production-ready: common storage controllers and all SAN boot
are absent from the kernel (HW-1), the BMC and watchdog that make a headless server operable and
self-recovering are unreachable/unconfigured (HW-5, HW-6), Intel ECC reporting is missing
(HW-7), md/LVM roots cannot boot (HW-4), and the hardware gate that should catch all of this is
both unfilled and, as coded, incapable of proving the lines it claims to check (HW-2, HW-3) —
with every automated cell having run only on virtio devices (HW-8).
