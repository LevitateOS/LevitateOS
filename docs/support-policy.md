# Support policy

2026-12-09 (EmberOS section added 2026-12-15). This is the support policy for LevitateOS, AcornOS and EmberOS: which releases get fixes, how often releases come, how fast a security fix is targeted, and what happens when a base line reaches end of life.

## What is supported

- **The latest release of each operating system.** There are no separate patch branches and no long-term releases: a fix ships as a new signed release, and an older release gets it only by updating to the latest one.
- **Updating is the support path.** The system checks once a day and shows a notice when a newer release exists; nothing is downloaded or installed until you ask. On an A/B installation, `recab update` installs the release into the other root. On a mutable installation, `recupdate apply` or the Updater app installs it in place. Software installed through Recipe updates when its recipe does: shipped recipes through the refreshes below, your own when you or your agent edit them; `recipe update` installs the version the selected recipe names.
- **The latest releases are LevitateOS 1.4, EmberOS 1.4 and AcornOS 1.1.** LevitateOS and EmberOS are production releases, tested in virtual machines only, with no records from real hardware and no root key. AcornOS 1.1 is a preview. Older releases receive no fixes of their own: an installed system is supported by moving to the latest release. The published EmberOS 1.0 installer could not finish the default server set, so a 1.0 system may need a reinstall.

## Release cadence

- **One scheduled release per operating system in the first full week of each month.** It carries a full relock of the base, desktop and app pins, a kernel bump within its line, and every fix merged since the last release.
- **Out-of-band releases** use the same pipeline for the urgent cases listed below, so an urgent fix does not wait for the monthly date.
- **Base moves are planned releases** on the dates in this policy. They are not mixed with an out-of-band release.

## How fast a fix is targeted

These are targets, not promises. This is a small project, and an urgent release needs a build, a test round and the owner's signing key.

- **Urgent: a release within 7 days of the upstream fix.** This covers a flaw in anything we ship that is on the CISA list of known exploited vulnerabilities, that Fedora rates Critical, or the equivalent severity from Alpine or Rocky Linux, a kernel line that reached end of life, and a base past its support end.
- **Everything else: the next monthly release**, at most about four weeks away. Routine Firefox, OpenSSL, curl and glibc advisories are in this group.
- **Shipped recipes** (the programs you install through Recipe that are not part of an OS release) are refreshed in the recipes repository: an urgent fix within 7 days, and other refreshes in a monthly sweep. Recipes you or your agent write are yours to update; they reach you when you edit them.
- The kernel and OpenSSL have no fast path of their own: the base is replaced only by a signed release, so the release is their security channel, as for nearly everything the system ships.
- **Our own programs and Firefox have paths of their own (decided 2026-12-21 / 2026-12-26).** Firefox's own updater stays off by policy. Between two releases we can publish a newer Firefox, or a newer version of any of our own programs (`rec*`, the desktop apps, `reclogin`, `recweb`, `recfirewall`), as an update signed with the release key. The daily check finds it and shows a notice, and `recipe --system update firefox` (or the Recipe app) installs it; nothing is downloaded or installed until you ask. For Firefox, the build is the one Fedora or Alpine signed, so it comes only after they have built it. The targets above do not change, and we promise no number of days for it.

## Support period of a release line

A release line is supported until its **support end**: the date by which we promise to have moved it to the next upstream base. After that date it receives no more fixes, because the base it is built from no longer receives upstream fixes.

- A release whose variant declares a support end records it in `/etc/os-release` as `SUPPORT_END`, and `recupdate check` reports whether support is okay, ending (30 days or less) or ended. All three systems declare 2027-07-01 for their current lines (below). The 1.0 releases carry no such field; for them, this page and the release notes are the record.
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

AcornOS follows one Alpine branch at a time. AcornOS 1.0 was on Alpine 3.24; AcornOS 1.1 (serial 2) moved it to Alpine 3.25, and AcornOS 1.2 (serial 3) stays on Alpine 3.25. Each later move is prepared on the Alpine release candidates and released within 2 weeks of the new Alpine stable. In that window the desktop, which comes from Alpine community, has no upstream fixes.

**Support end is declared release by release.** AcornOS 1.2 declares `SUPPORT_END=2027-07-01`, the same date as LevitateOS and EmberOS; AcornOS 1.0 declared none.

AcornOS ships Firefox ESR, Mozilla's long-term release (Alpine's `firefox-esr`; decided by the owner): Alpine 3.25's `firefox` stopped at 161.0.1 without security fixes, while its `firefox-esr` still gets them. LevitateOS ships Fedora's `firefox`.

## EmberOS: Rocky Linux 10

EmberOS follows one Rocky Linux minor release at a time. It is built from Rocky Linux 10.3 today (BaseOS and AppStream, checked per RPM against repository checksums and the release key). The locks take 10.3 from Rocky's vault once the vault has it, and until then from Rocky's current path `pub/rocky/10.3`, which drops superseded builds over time; every pinned file is kept in our own mirror (`cargo xtask mirror`), so a lock on that path keeps working after the builds leave it.

- **Rocky Linux 10 receives upstream fixes until about May 2032** (10-year RHEL 10 lifecycle; minor releases roughly every 6 months). EmberOS locks one minor release at a time and moves to the next minor when it must (see the next point); monthly releases relock the same minor, so they pick up whatever Rocky has fixed in it.
- **EmberOS is on Rocky Linux 10.3 (decided 2026-12-14, replacing an earlier decision the same day to stay on 10.2).** 10.2 gets no further fixes from Rocky now that 10.3 is out. On 2026-12-14 the vault held 10.0, 10.1 and 10.2 only, so the 10.3 lock names `pub/rocky/10.3` URLs; `cargo xtask base lock` asks the vault first (`repodata/repomd.xml`) and uses it as soon as it answers, so the next relock after Rocky moves 10.3 into the vault names vault URLs. Source RPMs are looked up on both paths. When 10.4 comes, the move to it is the same kind of release.
- **The move to the next minor is one ordinary signed release that reaches installed systems as an ordinary update:** `recab update` on an A/B installation, `recupdate apply` (or the recweb console, where installed) on a mutable one. It is not a reinstall, and `/home` and the machine's own files in `/etc` stay in place. Updating EmberOS 1.1 to 1.2 is tested in both install modes; EmberOS 1.0's published installer could not finish the default server set, so a 1.0 system may need a reinstall from the latest release.
- **No desktop stack to go stale:** unlike the Alpine community window above, EmberOS carries no desktop/Qt/Firefox from a community repository; the server groups (network, firewall, manuals, filesystems) come from BaseOS/AppStream, and web-console (recweb) from the LevitateOS prebuilt `tools` release.
- **Support end is declared release by release.** EmberOS 1.2 declares `SUPPORT_END=2027-07-01`, the date by which it moves to Rocky Linux 10.4 if 10.3 is no longer receiving fixes; the 1.0 and 1.1 previews declared none. Later lines follow the same mechanism as LevitateOS above.

## What this policy does not promise

- No long-term release, no backports to older releases, and no fixed hour of day for a release.
- Ordinary bug fixes that are not security fixes go into the next release; they do not create one.
- A machine that does not update keeps running. It just stops receiving fixes.

Security reports and how they are handled are in [`SECURITY.md`](../SECURITY.md).
