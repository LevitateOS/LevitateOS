# Prompt: three-part versions

Move LevitateOS, AcornOS, EmberOS and BLOODLOSS to three-part versions: MAJOR.MINOR.PATCH.

Why: the same version has been published more than once. `levitateos-6` and `levitateos-7` both have
`os_version` "1.4", and `levitateos-3` and `levitateos-4` both have "1.2". Nobody can tell from the
version which one a computer runs, and the ISO name is made from `os_id` and `os_version`, so it is the
same too.

## The rule

- MAJOR: the base changes, only when the owner says so. MINOR: something new that people notice.
  PATCH: a system release without something new: distribution packages, the kernel, the start of the
  computer, `/etc`.
- A fix in one of our own programs is no system release. It goes out as an update of that program
  (`cargo xtask release app-update`) and leaves `os_version` alone (`AGENTS.md`, "How a change reaches
  a computer").
- A published version is never used again for that system. Every new `release_serial` gets a new
  `os_version`.
- Always write all three numbers: 1.5.0, never 1.5. "1.5" only means the whole series.
- The systems share MAJOR.MINOR. PATCH is each system's own, so one can ship a fix alone.
- Systems keep comparing serials only. Do not change that.

## Do this

1. Read `AGENTS.md` first and follow it. Other sessions edit this checkout too: commit with explicit
   pathspecs and leave their uncommitted files alone.
2. Find everything that reads, prints, parses, sorts or builds a path or URL from the version: xtask
   (start with `tasks/generate.rs` and `tasks/release/`), `distro/builder`, the submodules (recab,
   recmcp, recipe and the others), the website (release pages, notes files, download links,
   `check:truth`), the install tests and the scripts. Fix what assumes two parts. Published two-part
   versions such as 1.4 must keep working everywhere: installed systems have them, and their pages and
   links must not break.
3. Add a check to the release flow, before anything is built or uploaded. It refuses an `os_version`
   that is not three plain numbers, that this system has already published, or that is not higher than
   its last published version. Compare as numbers (1.10.0 is higher than 1.9.0) and read 1.4 as 1.4.0.
   The error says what is wrong and which version to use instead. Re-running or resuming the
   publication of the same serial must still work.
4. Write the rule in `docs/release-runbook.md` (section 1 now says "the next minor version"), in
   `.agents/skills/levitate-publish/references/release-checklist.md`, in the comments of the four
   `distro.toml` files, and anywhere else that explains versions. One place holds the full rule; the
   others point to it.

## Do not

- Change any `os_version` or `release_serial` now. The next release picks its own: 1.4.1 without
  something new, 1.5.0 when it brings something new. The new check must not make `cargo xtask check` fail while
  the files still say the published 1.4; it belongs to releasing.
- Rename, retag or re-upload anything already published, or change old release notes.
- Publish or deploy anything.

## Check it

Run `cargo xtask check` and the website's checks. Then show the release check's real output for:

| Version | Situation | Expected |
|---|---|---|
| 1.4 | with a new serial | refused |
| 1.4.0 | 1.4 is published | refused |
| 1.4.1 | 1.4 is published | accepted |
| 1.5 | 1.4 is published | refused |
| 1.10.0 | after 1.9.0 | accepted |

Try these without leaving changes in the `distro.toml` files. `AGENTS.md` says no unit tests, so do not
add any.

## Finish

Commit as you go, submodules first and then the superproject pointer. Do not push: list the commits and
ask the owner. Delete this file in your last commit. End with what you changed, what you found that
assumed two parts, and anything you could not check.
