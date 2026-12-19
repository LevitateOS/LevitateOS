# Hardware checks

What a person checks on real machines before a release is published. The VM
gate (`cargo xtask gate run`, `testing/gate.toml`) covers what a virtual
machine can show; Wi-Fi, sound, suspend, screens and real graphics need these.
Design: `docs/production-readiness-designs/21-testing-and-ci.md`, parts 4 and 5.

| File | What it is |
|------|------------|
| `machines.toml` | the machines, and for which distros each is required |
| `checklist.md` | the template: one line per check, each given `[pass]`, `[fail]` or `[n/a]` |
| `collect.sh` | POSIX sh collector run on the installed system: os-release, kernel, CPU and microcode, CPU vulnerabilities, PCI and USB devices with their drivers, failed firmware loads, failed services, sound cards, screens, power supplies, network interfaces, session processes; it only reads and sends nothing |

## Recording a machine

1. Install the release on the machine and go through a copy of `checklist.md`.
2. On the installed system, from a copy of the repo (USB stick or a raw GitHub
   download; the images do not carry it), as root:
   `sh testing/hardware/collect.sh > <machine>.collect.txt`.
3. In a checkout:
   `cargo xtask gate record-hardware <os> <version> <machine> <filled checklist> <machine>.collect.txt`
   (`--relock` for a relock release: only the "Boot and login" lines). It refuses a line
   without a result and copies both files to
   `testing/verification/hardware/<os>-<version>/<machine>.md` and `.collect.txt`.
4. Commit the entry with the release.

`cargo xtask release publish` reads the entries: a `full` release needs one on
every machine `machines.toml` marks required for its distro, with every line
`[pass]` or `[n/a]`; a `relock` release needs one required machine whose "Boot and login" lines
passed (`testing/gate.toml` `[hardware]`). `--allow-missing-hardware "<reason>"`
waives only missing records and writes them into the signed `release.json`
under `verification.hardware`; the gate report must still pass, and an existing
record with a failed or blank line still refuses.
