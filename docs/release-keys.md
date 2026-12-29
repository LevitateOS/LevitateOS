# Release keys

How the release signing keys are made, kept and used, and what to do when one
is lost or stolen. Design and reasons:
`docs/production-readiness-designs/02-release-key-and-channel-trust.md`. The
short version for users is in `SECURITY.md`. The file formats are in
`docs/release-engineering.md`, sections 2 and 10.

## Keys and files

| Key | Public half | Private half | Signs |
| --- | --- | --- | --- |
| `2026-11` | `distro/keys/release/2026-11.pub` | today `~/.config/levitate/release.key` (plain); after the encrypt step `~/.config/levitate/release-keys/2026-11.age` | releases and channels until the cut-off |
| `2026-12` (not made) | `distro/keys/release/2026-12.pub` | `~/.config/levitate/release-keys/2026-12.age`, plus the USB sticks and paper | releases and channels after the cut-off |
| `2026-12.root` (not made) | `distro/keys/release/2026-12.root.pub` | two USB sticks in two buildings, plus paper; never decrypted on the dev machine | `revoked.json`; a release only to recover |

The file name gives the role: `<name>.root.pub` is a root key, any other
`<name>.pub` a release key. `distro/keys/release/revoked.json` (+ `.sig`) is the
list of withdrawn keys every new base carries as its floor, once the first list
is published. The build refuses a floor that no committed `*.root.pub` verifies
(`LEVITATE_OMIT_REVOCATION_FLOOR=1` builds without it).

**Where things stand.** Today `2026-11` is the only key, and its private half
is the plain file `~/.config/levitate/release.key`. 1.1 is signed with that
file and ships `2026-11.pub` alone: no new release key, no root key, no floor.
<!-- true while distro/keys/release holds no *.root.pub; change when one is added -->
The owner decided on 2026-12-29 that this key is enough: 1.4 is signed with it
alone too, and no root key is made. The parts below about a root key and the
list of withdrawn keys describe what the tools can do, not work that waits.

A private key file is the Ed25519 seed encrypted with the `age` passphrase
format (scrypt). The standard `age -d` opens it on any machine; inside is

```
levitate-release-key 1
name: 2026-12
role: release
seed: <44 base64 characters>
```

Only one program opens these files: `levitate-release-key`
(`tools/release-key`). It reads the passphrase from the terminal (`/dev/tty`),
never from an argument or the environment, keeps the seed in memory only and
wipes it after use, and makes itself non-dumpable so another process of the
same user cannot read its memory. It has no network code. `cargo xtask
release` never reads a private key: it writes the bytes to sign into files and
runs the signer on them.

## Installing the signer

Once, and again after every change to `tools/release-key`:

1. In a clean worktree at a reviewed, pushed commit, read the diff of
   `tools/release-key` since the last commit you installed.
2. Build a static binary:

   ```
   CC_x86_64_unknown_linux_musl=gcc cargo build --release --locked -p release-key --target x86_64-unknown-linux-musl
   ```

3. Install it root-owned:

   ```
   sudo install -o root -g root -m 0755 target/x86_64-unknown-linux-musl/release/levitate-release-key /usr/local/bin/levitate-release-key
   levitate-release-key --version
   ```

   `--version` prints the commit it was built from; a build from a tree with
   changes says so.
4. Copy the same binary to each USB stick, for the offline machine.

`cargo xtask release` checks that `/usr/local/bin/levitate-release-key` is
owned by root and writable by no one else before every signing step, and
prints its `--version`. `--signer PATH` uses another signer (for example the
copy on a USB stick); the run then warns.

## The 1.1 publish with today's key

1.1 must be signed by `2026-11`, the only key installed 1.0 systems trust.
Today that key is the plain file `~/.config/levitate/release.key`. The signer
opens a plain key only with `--allow-plain-key`, so with the signer installed
the 1.1 publish is:

```
cargo xtask release publish levitateos --allow-plain-key --dry-run
cargo xtask release publish levitateos --allow-plain-key
```

and the same for `acornos`. When `~/.config/levitate/release-keys/` holds no
`.age` key, xtask falls back to `~/.config/levitate/release.key` and says so.
`--key FILE` or `LEVITATE_RELEASE_KEY` name a key file directly.

The signer prints the SHA-256 of every file it signed and the public key it
signed with; publish checks both and prints them. `publish` stops before
anything is uploaded when the signature does not verify with a key of the
release and with a key the systems on the current release trust.

## Encrypting today's key (owner, right after the 1.1 publish)

This step is not run by any tool on its own. Run it once 1.1 is out:

```
mkdir -p -m 0700 ~/.config/levitate/release-keys
levitate-release-key encrypt ~/.config/levitate/release.key --out ~/.config/levitate/release-keys/2026-11.age
```

It asks for a new passphrase twice (at least 12 characters), writes the
`.age` file with mode 0600, and prints the public key. Check that it equals
`distro/keys/release/2026-11.pub`, copy the `.age` file to both USB sticks,
then remove the plain file:

```
shred -u ~/.config/levitate/release.key
```

From then on publish finds `2026-11.age` by itself and needs no
`--allow-plain-key`. Once `2026-12.age` is in the same folder too, name the
key with `--key` (xtask refuses to guess between several).

## The publish token

GitHub writes to `LevitateOS/releases` should not use the everyday `gh` login
that agent sessions share (D11). Make a fine-grained token on GitHub scoped
to `LevitateOS/releases` and `LevitateOS/sources`, with contents and releases
write on both (publish uploads the sources and pushes the channel and a tag
as well as the release assets; see `docs/release-runbook.md`), and store it
encrypted:

```
levitate-release-key token-encrypt --out ~/.config/levitate/release-keys/gh-token.age
```

It reads the token from the terminal without echo. Publish, refresh, resign
and `revoke --publish` find `gh-token.age` there (or `--token FILE`, or
`LEVITATE_RELEASE_TOKEN`), have the signer decrypt it (one more passphrase),
and pass it as `GH_TOKEN` to every `gh` and `git` call of that run only. `git`
pushes over https through `gh`'s credential helper. Without a token file the
run uses the everyday `gh` login and says so. Then take write access to
`LevitateOS/releases` and `LevitateOS/sources` away from the everyday login
and turn on branch protection for `main` in both.

## Ceremonies

All on an offline machine: boot a LevitateOS or AcornOS ISO with the network
unplugged and run the signer from a USB stick.

**Root key (once).**

```
levitate-release-key keygen --name 2026-12 --role root --out /media/stick/2026-12.root.age
levitate-release-key paper /media/stick/2026-12.root.age
```

A root key's passphrase must be at least 20 characters. Six or more random
words from a printed word list (five dice per word), with spaces between, make
one.

Copy the `.age` file to the second stick. Write or print the paper sheet:

```
LevitateOS release key 2026-12.root (role: root)
seed:   <44 base64 characters>
check:  <8 hex characters>
public: <44 base64 characters>
```

Bring back only the public line, as `distro/keys/release/2026-12.root.pub`.
Keep the two sticks and the paper in two different buildings.

**New release key (D2).** The same with `--name 2026-12 --role release`; its
`.age` file also goes to `~/.config/levitate/release-keys/` on the dev machine.
Commit `2026-12.pub` before the build of the first release after 1.1, so
that release's base trusts it.

**First list of withdrawn keys (the floor).** With the root key in place,
before the build of the first release after 1.1, publish an empty list so
every base from then on carries one:
write `revoked.json` as `{"kind": "revoked", "schema": 1, "serial": 1, "date": "<today>",
"revoked": []}` on the offline machine, sign it with
`levitate-release-key sign /media/stick/2026-12.root.age revoked.json`, then
`cargo xtask release revoke --publish revoked.json` on the dev machine. It
checks the root signature and refuses while a release on offer names no root
key in its `keys` that verifies the list, because systems on it cannot apply
the list. For this first list that is every release so far (1.0 and 1.1 carry
no root key): pass `--allow-unreached <tag>` for each. Then it pushes the pair
to `channels/` and copies it into `distro/keys/release/`; commit both files
there.

## Backup drill

Once a year, and after each ceremony: on the offline machine,

```
levitate-release-key restore --out /tmp/2026-12.root.age
```

Type the seed from the paper sheet. The signer checks the `check` value,
prints the public key, and asks for a passphrase for the restored file (for a
root key at least 20 characters, six or more random words from a printed word
list, five dice per word). The
public key must equal the committed `.pub`. Delete the restored file and record
the date in `docs/release-readiness.md`.

## Offline signing

Any signing step can run on the offline machine (needed for the root key, and
for a release key kept off the dev machine):

```
cargo xtask release publish levitateos --prepare /media/stick/out
# offline:
levitate-release-key sign /media/stick/KEY.age /media/stick/out/release.json /media/stick/out/stable.json /media/stick/out/programs.json
# back on the dev machine:
cargo xtask release publish levitateos --signatures /media/stick/out
```

`--prepare` writes the exact bytes and a `SHA256SUMS`; `--signatures` checks
the sums and that the bytes are still what this release would sign, then goes
on from the verify step. A prepared channel older than 7 days is refused;
prepare it again. `programs.json` is the list of program updates. `refresh`, `resign` and
`app-update` take the same two options and print the exact offline command.

## Routine

- **Monthly:** `cargo xtask release refresh all`. It re-signs each system's channel
  and its list of program updates (`channels/<os>/programs/index.json`)
  with new `issued` and `expires` dates (45 days apart), one passphrase, and
  reads them back. `cargo xtask release status` shows the days left of both and exits
  1 below 10 days. A weekly workflow in `LevitateOS/releases`
  (`.github/workflows/channel-expiry.yml`) fails below 10 days too, so GitHub
  emails you.
- **Every publish:** `release publish` refuses a release built from a tree with
  changes or from commits not on GitHub, or naming a submodule commit its
  superproject commit does not record (`--allow-dirty`, `--allow-unpushed`),
  a tree whose pinned files the LevitateOS mirror lacks (`--skip-mirror-check`),
  a serial other than the channel's + 1 (`--allow-serial-gap`), and stops
  before uploading when a signature does not verify. It changes nothing in a
  release the channel already shows, except through `resign`. Its last step
  tags the superproject commit the release was built from as `<os>-<serial>`
  and pushes the tag.

## Retiring `2026-11` (D2)

1. 1.1 ships `2026-11.pub` alone. The first release after it ships
   `2026-11.pub`, `2026-12.pub` and `2026-12.root.pub`, signed by `2026-11`.
   Until the cut-off, publish and refresh keep every `.sig` one line long,
   because 1.0 reads only one line.
2. Pick the cut-off date: 90 days after 1.1, or the 1.0 end of support if that
   is earlier. Write it in `distro/keys/release/README.md` as
   `Cut-off: YYYY-MM-DD` and the bridge release of each OS as
   `Bridge <os>: <serial>` (the first release whose base ships `2026-12.pub`).
   Announce it in the release notes and on the website.
3. On the cut-off, delete `2026-11.pub`, build the next release, and publish
   it with `--key ~/.config/levitate/release-keys/2026-12.age`. `2026-11` is
   retired, not revoked: the 1.1 ISO keeps installing and resumed updates keep
   working.
4. A 1.0 system that did not update in time reaches the bridge by hand.
   `cargo xtask release status` prints the two commands:

   ```
   sudo env RECUPDATE_CHANNEL_URL=https://github.com/LevitateOS/releases/releases/download/<os>-<serial>/release.json recupdate apply
   sudo env RECUPDATE_CHANNEL_URL=https://github.com/LevitateOS/releases/releases/download/<os>-<serial>/release.json recab update
   ```

5. Revoking `2026-11` later (D12) happens only on a sign of a leak or at the
   1.0 end of support. First
   `cargo xtask release resign <os>-<bridge serial> --replace 2026-11 --bridge`:
   the bridge release's `release.json.sig` gets a `2026-12` line in place of
   the `2026-11` line, and the release gains `bridge.json` + `bridge.json.sig`
   signed by `2026-11` alone, for 1.0 systems; their bridge command then names
   `bridge.json`. Then revoke as below. `resign` refuses to leave the bridge
   release's `release.json.sig` more than one line long without `--bridge`,
   because 1.0 systems read it and accept one line only.

## Runbooks

**Release key stolen or suspected.** Assume the GitHub credentials of the same
user are gone too.

1. From a machine that is not the dev machine: revoke every `gh` and personal
   access token of the account, rotate its SSH keys, check the collaborators
   and deploy keys of `LevitateOS/releases`, turn on branch protection for
   `main`, and check `channels/` and the release assets (`cargo xtask release
   status`).
2. Clean or rebuild the dev machine before it touches a key again.
3. New release key ceremony, offline.
4. Re-sign every release still on offer with the root key, offline:
   `release resign <tag> --prepare DIR`, sign offline, `release resign <tag>
   --signatures DIR`.
5. Withdraw the key. First sign the channels and the lists of program updates
   anew: run `release refresh all` with the new key where the installed systems trust
   it, else with the root key (offline). Installed systems refuse a list that only the withdrawn
   key signed, so publish the withdrawal after that, never before. Then
   `release revoke --add <name> --reason "<text>"` writes the
   next unsigned `revoked.json`. It refuses while a release on offer or a list of
   program updates is signed by that key alone, and names it (`--leave-unsigned TAG` for one
   whose base trusts only that key). Sign it with the root key offline, then
   `release revoke --publish revoked.json`; commit the copy it puts into
   `distro/keys/release/`. It names every release on offer whose `keys` hold
   no root key that verifies the list (`--allow-unreached TAG` to go on):
   systems on those releases keep trusting the withdrawn key until they
   update.
6. Build the next release with the new `.pub` and without the old one;
   `publish --prepare`, sign with the root key offline (the new key is not
   trusted yet), `publish --signatures`.
7. Publish a GitHub security advisory and a website note with the date of the
   suspected leak and the serials that are genuine.
8. Systems that applied a release signed by the stolen key after the leak must
   <!-- true while distro/keys/release holds no *.root.pub; change when one is added -->
   be reinstalled. Systems whose base carries no root key (1.0 and 1.1)
   cannot be protected by revocation; they need a reinstall from a current
   ISO.

**Release key lost (disk failure).** Restore it from a USB stick or the paper
sheet (`levitate-release-key restore`). If every copy is gone, sign the next
release with the root key (offline flow) and add a new release key in it.

**Root key lost.** A release signed by the release key adds a new root key from
a fresh ceremony. Both keys lost: no installed system can receive another
update; reinstall.

**GitHub account taken over.** The attacker can delete or freeze releases but
cannot sign. Frozen channels show the stale warning after `expires`. Deleting
`revoked.json` makes `apply` refuse on systems that know a list (they can go on
with `--skip-revocation-check`). Recover the account as in step 1 above, then
`release refresh all` (the channels and the lists of program updates) and, if needed, `release revoke --publish` the last list
again.

## What installed systems do

- `recupdate` accepts a signature from any key in
  `/usr/share/levitate/release-keys/` that is not withdrawn. A `.sig` file may
  hold several lines; one good line is enough.
- It fetches `channels/revoked.json` on every check, remembers the newest list
  it verified (`/var/lib/recupdate/revoked.signed`, the list with its
  signature), and joins it with the floor
  in the base. <!-- true while distro/keys/release holds no *.root.pub; change when one is added -->
  A base that carries no root key (1.1) counts the
  check as made and says that no list can apply to it. `apply` and `fetch`
  refuse when the list cannot be checked;
  `--skip-revocation-check` or `RECUPDATE_SKIP_REVOCATION_CHECK=1` goes on with
  the lists this system already has. `--trust-revoked-key NAME` or
  `RECUPDATE_TRUST_REVOKED_KEY=NAME` accepts one withdrawn key, with a warning
  on every use.
- Recipe reads the list of program updates with the same keys, the same withdrawn
  keys and the same two overrides, at every use and not only when it fetches the list. A
  program whose signing key is withdrawn is no longer offered.
- `recupdate` warns, and never refuses, when the channel is past `expires`, older than
  a channel it saw before, dated after its own clock, or carries no dates.

## The signer's remaining limit

Someone with a shell as the owner's user cannot change the installed signer and
cannot read its memory. They can still:

- change xtask so it asks the signer to sign other bytes than you think. This
  is caught: the signer prints the SHA-256 of each file it signs, publish
  prints them too, and publish verifies and reads back exactly what it
  uploads.
- show a fake passphrase prompt in your terminal. This is not caught. Only a
  hardware token (D1), whose secret never leaves the device, removes it. Type
  the passphrase only right after running a command yourself, and keep the
  root key off the dev machine.
