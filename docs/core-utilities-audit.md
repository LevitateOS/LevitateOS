# Rust core utilities: audit of the GNU differences (LevitateOS 1.1)

The core utilities of LevitateOS and EmberOS are uutils coreutils 0.13.0 (glibc
build), the only ones on the system. AcornOS uses the musl build and keeps the GNU
programs beside it in `/usr/lib/gnu-coreutils/bin`, with GNU `mv`, `pinky`, `users`,
`who` and `stdbuf` under their usual names. On the 1.1 trial an
automated comparison ran 1,479 commands (and their options) under four locales
(C, C.UTF-8, en_US.UTF-8, de_DE.UTF-8) with GNU and Rust coreutils, comparing
stdout, stderr, exit status and files left behind. It found 185 differing probes,
covering 31 distinct differences. Every shipped shell script and embedded command
was checked against them:

| Difference | Where it appears | Shipped scripts |
| --- | --- | --- |
| `ls -RL` exit code and missing-link message | error path only | not used |
| `ls --color` default palette/ordering | display only | `shell-ux` uses `dircolors -b` and `ls --color=auto`; colours are still applied, only the order differs |
| `ls -m` byte/control-character quoting | display only | not used |
| `ls` date/locale formats, `total` vs localized header, `-G`, `-n`, `-lh` | display only | not used in scripts |
| `stat -c %N` link quoting, `%C` security context, `%F` localized type, German column formats | display/report only | `%N` is used by the `interrupted-change` test symmetrically on both sides, so the format does not affect its comparison; no product script uses it |
| `date -d` relative wording, invalid-date quotes | input parsing/wording | `date -d` is not used by product scripts; only error-message quoting differs |
| `chown`/`chmod` message wording, `chown -v` format | diagnostics only | scripts rely on exit status only |
| `cp` error wording, `--reflink`, `--parents` error hint, `--help` heading | diagnostics only | scripts rely on exit status only |
| `cp -b` / `cp --backup=numbered` metadata ownership of target and backup | filesystem result | not used by shipped scripts |
| `cp --preserve=xattr` POSIX ACL copy (comparison showed getfacl digest difference) | filesystem result | `recstrap` uses `cp -aT --preserve=xattr` on the image tree; a local test with uutils 0.13.0 confirmed modes, ownership, user xattrs and `security.selinux` are preserved; no shipped image tree carries POSIX ACLs. A future image or test that does needs its own check. |
| `install`, `mkdir`, `mktemp`, `timeout`, `ln`, `rm`, `rmdir` error wording | diagnostics only | scripts rely on exit status only |
| `timeout` invalid program message | diagnostics only | scripts rely on exit status only |
| `comm` unsorted-file diagnostic ordering | diagnostics only | not used |
| `env` missing-command wording and `-S` shell hint, `--null` message | diagnostics only | scripts rely on exit status only |
| `id` missing-user wording and localized group label | diagnostics only | scripts rely on exit status only |
| `stty` error wording | diagnostics only | not used by product scripts |
| `dircolors -b` colour database ordering | output data | `shell-ux` exports it; GNU `ls`/uutils `ls` both accept it; only ordering differs |
| `ptx` column output | output data | not used |
| `chroot` error wording | diagnostics only | `recsetup` uses `chroot`; exit status and behaviour work, only the message wording differs |
| `users`, `who`, `who -b` | login records | on musl these are kept GNU via `musl_keeps()` (the static uutils program has no login-record support); on glibc uutils prints no records, and no shipped script uses `who`/`users` (recweb has its own utmp reader) |
| `dir`, `cp --help`, `cp -a /dev/full` wording, localized `seq`/`expr`/`tee`/`tty`/`sha256sum` messages | display/diagnostics only | scripts rely on exit status only |

uutils 0.13.0's `mv` to another filesystem gives every file the time of the move and
drops the set-user-ID and set-group-ID bits of files inside a moved folder (uutils
issue 6004); owners, modes, hard links and extended attributes stay, and a move within
one filesystem changes nothing. No shipped script moves files to another filesystem
where that matters. A script that must keep times and those bits uses `cp -a` and
removes the original. AcornOS keeps GNU `mv` (`musl_keeps()` in
`distro/builder/os-recipes/core-utilities.rhai`).

LevitateOS and EmberOS have no `chcon` and `runcon`: the Rust build has no SELinux, and
nothing shipped calls them. The Rust `stdbuf` carries its own preload library and
needs no file of GNU coreutils.
