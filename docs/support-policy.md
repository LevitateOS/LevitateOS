# Support policy

2026-12-09 (EmberOS section added 2026-12-15). This is the support policy for LevitateOS, AcornOS and EmberOS: which releases get fixes, how often releases come, how fast a security fix is targeted, and what happens when a base line reaches end of life.

## What is supported

- **The latest release of each operating system.** There are no separate patch branches and no long-term releases: a fix ships as a new signed release, and an older release gets it only by updating to the latest one.
- **Updating is the support path.** The system checks once a day and shows a notice when a newer release exists; nothing is downloaded or installed until you ask. On an A/B installation, `recab update` installs the release into the other root. On a mutable installation, `recupdate apply` or the Updater app installs it in place. Software installed through Recipe updates from the recipe catalog, as usual.
- **1.0 is a preview.** LevitateOS 1.0 and AcornOS 1.0 receive no fixes of their own: a 1.0 system is supported by updating to the latest release. EmberOS 1.0 is unreleased; its first release follows the same rule once published.

## Release cadence

- **One scheduled release per operating system in the first full week of each month.** It carries a full relock of the base, desktop and app pins, a kernel bump within its line, and every fix merged since the last release.
- **Out-of-band releases** use the same pipeline for the urgent cases listed below, so an urgent fix does not wait for the monthly date.
- **Base moves are planned releases** on the dates in this policy. They are not mixed with an out-of-band release.

## How fast a fix is targeted

These are targets, not promises. This is a small project, and an urgent release needs a build, a test round and the owner's signing key.

- **Urgent: a release within 7 days of the upstream fix.** This covers a flaw in anything we ship that is on the CISA list of known exploited vulnerabilities, that Fedora rates Critical, or the equivalent severity from Alpine or Rocky Linux, a kernel line that reached end of life, and a base past its support end.
- **Everything else: the next monthly release**, at most about four weeks away. Routine Firefox, OpenSSL, curl and glibc advisories are in this group.
- **Catalog recipes** (the programs you install through Recipe, which are not part of an OS release) reach you through the recipe catalog: an urgent catalog fix is refreshed in the recipes repository within 7 days, and other refreshes go in with a monthly sweep.
- Firefox, the kernel and OpenSSL have no fast path of their own. Firefox's own updater is off by policy and the base is replaced only by a signed release, so the release is the security channel for everything the system ships.

## Support period of a release line

A release line is supported until its **support end**: the date by which we promise to have moved it to the next upstream base. After that date it receives no more fixes, because the base it is built from no longer receives upstream fixes.

- A release whose variant declares a support end records it in `/etc/os-release` as `SUPPORT_END`, and `recupdate check` reports whether support is okay, ending (30 days or less) or ended. LevitateOS declares one (2027-07-01 for the Fedora 45 line, below); the other variants declare theirs release by release. The 1.0 releases carry no such field; for them, this page and the release notes are the record.
- The tools show a notice when a line is ending or ended, beside the notice for a newer release. Nothing blocks you from using the system; the notice says what to do.
- To stay supported, update to the latest release. If no newer release exists yet when a line ends, this page and the release notes say when the next one is planned.

## LevitateOS: Fedora 45 now, Fedora 46 next

LevitateOS sits on one Fedora branch at a time. It is built from Fedora 45 today.

- **Fedora 45 end of life is expected about December 2027.** Fedora stops fixing it then.
- **Fedora 46 general availability is expected about May 2027.** LevitateOS moves to Fedora 46 within 8 weeks of general availability, and always before Fedora 45 reaches end of life. That promise date is the line's support end, at the latest Fedora 45's end of life.
- **The move is one ordinary signed release, and it reaches installed systems as an ordinary update:** `recab update` on an A/B installation, `recupdate apply` or the Updater on a mutable one. It is not a reinstall. `/home` and the machine's own files in `/etc` stay in place.
- **Software you installed yourself may need attention.** A program installed through Recipe can link a library the new base no longer carries. Reinstall it after the move; the release notes name known cases.
- **A line that reaches Fedora end of life before the move is an urgent item.** A system still on the old line after its support end gets no more fixes: update it to the newest release.

## AcornOS: Alpine

AcornOS follows one Alpine branch at a time. AcornOS 1.0 is on Alpine 3.24, whose community repository (the desktop, Qt, Firefox) already gets no upstream fixes; serial 2 moves it to Alpine 3.25. Each later move is prepared on the Alpine release candidates and released within 2 weeks of the new Alpine stable. In that window the desktop, which comes from Alpine community, has no upstream fixes.

## EmberOS: Rocky Linux 10

EmberOS follows one Rocky Linux minor release at a time. It is built from Rocky Linux 10.2 vault repositories today (BaseOS and AppStream, checked per RPM against repository checksums and the release key).

- **Rocky Linux 10 receives upstream fixes until about May 2032** (10-year RHEL 10 lifecycle; minor releases roughly every 6 months). EmberOS locks one minor release at a time and moves to the next minor when it must (see the next point); monthly releases relock the same minor, so they pick up whatever Rocky has fixed in it.
- **EmberOS stays on Rocky Linux 10.2 for now (decided 2026-12-14), and 10.2 gets no further fixes from Rocky now that 10.3 is out.** Why it stays: the locks take their packages from Rocky's vault, which keeps a minor release for good, and 10.3 is current at `pub/rocky/10.3` but not in the vault yet (on 2026-12-14 the vault held 10.0, 10.1 and 10.2); the `pub` path drops builds over time, so a lock on it would rot. What follows: a 10.2 EmberOS gets no Rocky security or bug fixes, so before EmberOS 1.0 is released it must move to 10.3, from the vault if 10.3 is there by then, otherwise with every pinned file held in our own mirror (`cargo xtask mirror`). An EmberOS 1.0 on 10.2 is not to be published.
- **The move to the next minor is one ordinary signed release, and it reaches installed systems as an ordinary update:** `recab update` on an A/B installation, `recupdate apply` (or the recweb console, where installed) on a mutable one. It is not a reinstall. `/home` and the machine's own files in `/etc` stay in place.
- **No desktop stack to go stale:** unlike the Alpine community window above, EmberOS carries no desktop/Qt/Firefox from a community repository; the server groups (network, firewall, manuals, filesystems) come from BaseOS/AppStream, and web-console (recweb) from the LevitateOS prebuilt `tools` release.
- **Support end is declared release by release.** EmberOS 1.0 is unreleased and declares none yet; once published, its line follows the same `SUPPORT_END` mechanism as LevitateOS above.

## What this policy does not promise

- No long-term release, no backports to older releases, and no fixed hour of day for a release.
- Ordinary bug fixes that are not security fixes go into the next release; they do not create one.
- A machine that does not update keeps running. It just stops receiving fixes.

Security reports and how they are handled are in [`SECURITY.md`](../SECURITY.md).
