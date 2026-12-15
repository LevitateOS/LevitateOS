# Rust core utilities: audit of the GNU differences (LevitateOS 1.1)

LevitateOS 1.1 replaces GNU coreutils with uutils coreutils 0.13.0 (glibc build) in
`/usr/bin`, keeping the GNU programs in `/usr/lib/gnu-coreutils/bin`; AcornOS uses
the musl build with GNU `mv`, `pinky`, `users` and `who` kept. On the 1.1 trial an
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
| `cp --preserve=xattr` POSIX ACL copy (comparison showed getfacl digest difference) | filesystem result | `recstrap` uses `cp -aT --preserve=xattr` on the image tree; a local test with uutils 0.13.0 confirmed modes, ownership, user xattrs and `security.selinux` are preserved; no shipped image tree carries POSIX ACLs. If a future image or test does, keep `cp` GNU via `faulty()`. |
| `install`, `mkdir`, `mktemp`, `timeout`, `ln`, `rm`, `rmdir` error wording | diagnostics only | scripts rely on exit status only |
| `timeout` invalid program message | diagnostics only | scripts rely on exit status only |
| `comm` unsorted-file diagnostic ordering | diagnostics only | not used |
| `env` missing-command wording and `-S` shell hint, `--null` message | diagnostics only | scripts rely on exit status only |
| `id` missing-user wording and localized group label | diagnostics only | scripts rely on exit status only |
| `stty` error wording | diagnostics only | not used by product scripts |
| `dircolors -b` colour database ordering | output data | `shell-ux` exports it; GNU `ls`/uutils `ls` both accept it; only ordering differs |
| `ptx` column output | output data | not used |
| `chroot` error wording | diagnostics only | `recsetup` uses `chroot`; exit status and behaviour work, only the message wording differs |
| `users`, `who`, `who -b` | login records | on musl these are kept GNU via `musl_cannot()` (the static uutils program has no login-record support); on glibc uutils prints no records, and no shipped script uses `who`/`users` (recweb has its own utmp reader) |
| `dir`, `cp --help`, `cp -a /dev/full` wording, localized `seq`/`expr`/`tee`/`tty`/`sha256sum` messages | display/diagnostics only | scripts rely on exit status only |

`mv` remains GNU on every system because uutils 0.13.0 changes file times across
filesystems and loses set-user-ID bits inside moved folders (uutils issue 6004;
`faulty()` in `distro/builder/os-recipes/core-utilities.rhai`).
