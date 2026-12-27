# Release key and channel trust

Findings covered: OS-01 (blocker, B4), LEV-04 (high), OS-10 (high), LEV-09 (medium), OS-28 (medium), OS-27 (medium), OS-29 (medium)

Design only. Nothing here is built. Line numbers are from the tree on 2026-12-07. Revised the same day to answer the review (see "Review response" at the end).

## Problem

### The key (OS-01, LEV-04)

- One Ed25519 seed signs every release of both OSes. It is plain base64 in `~/.config/levitate/release.key` (45 bytes, mode 0600, 2026-11-15). The same user runs development and agent sessions, and that user also holds the `gh` credentials that can push to `LevitateOS/releases`. So anyone who gets a shell as that user has both the key and the push rights.
- `xtask/src/tasks/release.rs:95-111` (`signing_key`) reads the seed in clear text from `--key` or `LEVITATE_RELEASE_KEY`. `:115-138` (`keygen`) writes it in clear text and says "keep it on this machine only". There is no encrypted form and no backup command.
- `distro/keys/release/` holds only `2026-11.pub`. The builder copies every `*.pub` from there into recupdate's tree (`distro/builder/src/recipe/tools.rs:921-978`), and `distro/builder/os-recipes/install-tools.rhai:186-190` refuses any file in the keys input that is not `.pub`. `install_recupdate` (`:194-208`) deletes the key folder first, so a key removed from the repository leaves the image with the next base.
- `tools/recupdate/src/release.rs:156-182` trusts every `*.pub` in `/usr/share/levitate/release-keys`. All keys have equal rights. There is no revocation list. `SECURITY.md:24-26` only says a replacement key would be "announced in the release notes".
- `docs/release-readiness.md:16,29,171,317` record that the offline backup has not been done.

### No expiry, no revocation (OS-10, LEV-09)

- `Manifest` (`tools/recupdate/src/release.rs:42-57`) has no date that limits how long a channel file is valid. `date` is informational.
- `load_channel` (`:186-207`) accepts any channel with a valid signature and `serial >= installed`. A channel replayed or frozen at the current serial looks the same as "up to date" (`check.rs:27-37`). The daily `notice` treats every channel error as normal and exits 0 (`check.rs:111-119`), so even a hard failure is silent to the user.
- `verify` (`:281-310`) accepts a signature from any key in the folder (`:293`).

**Correction to the audit (OS-10 impact).** The "serial `u64::MAX` locks out genuine releases" harm only happens after a system *applies* the attacker's release: `check` and `notice` never change the installed serial; only `apply` does, by installing a new base whose `/usr/lib/levitate/release.json` carries the serial. A system that applied a release signed by a stolen key has already run attacker code as root. The lock-out is not a separate harm, and a cap on serial jumps on the client would not save that system. The publish side still needs a serial rule (OS-27) to stop owner mistakes.

**Fact that shapes the design.** The channel file is a byte copy of the release asset `release.json`, with the same `.sig` (`xtask/src/tasks/release.rs:662-666`). The same bytes are also verified by `load_medium_release` (`release.rs:228-277`, used by the installer's `fetch-parts` on old ISOs) and by `verify_fetched` (`:315-331`, used when an interrupted apply resumes). Both go through the same `verify` (`:281-310`). An expiry date inside `release.json` itself would make old ISOs unable to install and interrupted updates unable to resume. Expiry must live only in the channel copy. For the same reason, anything that makes `verify` refuse a key (revocation) also refuses ISOs and resumes signed by that key; section 6 handles this.

### Publish safety (OS-28, OS-27, OS-29)

- OS-28: `publish` signs (`release.rs:215-229`), uploads (`:230`) and pushes the channel (`:231`) without ever verifying the signature against a public key. A wrong `--key` file pushes a channel that every installed system rejects. Because `notice` swallows the error (`check.rs:117-118`), that outage is silent on every machine.
- OS-27: `upload` skips any remote asset with the same name and size (`:606-610`), so a rebuilt archive of equal size keeps the old bytes while the signed manifest names the new hash. Every client then fails the SHA-256 check. `channel` allows `old <= new` (`:652-660`), so the same serial can be republished with different content, and serials can jump.
- OS-29: `distro/builder/src/update_release.rs:413-420` only warns when `recipes/` is dirty. The manifest records `recipes.revision` (`:334`, `:395-421`), but not the superproject commit, the tool submodule commits, or a dirty flag. `identity()` (`:203-213`) has no source field. `publish` never looks at the repository state. The audit's reading is right.

### What 1.0 systems do today (fixed in the field)

Installed 1.0 systems run the 1.0 recupdate. They:
- trust every `*.pub` in their base's key folder, and nothing else; other files in that folder are ignored (`release.rs:161`, `.filter` on the extension `pub`);
- parse the channel as `Manifest` with serde defaults, so **unknown fields are ignored** (no `deny_unknown_fields` in `release.rs`; same in `tools/recipe/src/release.rs:112`);
- require `schema == 1` (`release.rs:298-302`);
- decode the whole `.sig` text as one base64 value of exactly 64 bytes (`:289-292`), so a `.sig` with two lines fails on 1.0;
- honour `RECUPDATE_CHANNEL_URL` (`:129-133`) and follow HTTP redirects (ureq defaults, `net.rs:10-16`). The channel file can have any name: the `.sig` URL is the file's URL plus `.sig` (`:192`), and the asset URLs come from the manifest itself (`fetch.rs:126-145`).

**recab and the desktop apps are not in the base.** recsetup copies `/usr/bin/recab` from the live medium into an A/B target at install time (`tools/recstrap/src/bin/recsetup/plan.rs:20-22`, `:630-640`). The Recab app and the Updater come from the medium's A/B-only and mutable-only trees (`plan.rs:641-655`; `recipes/rec-apps.rhai:4-11` leaves them out of `rec-apps`). Recipe's base entry owns only what `base.tar.zst` holds (`tools/recipe/src/release.rs:1-36`), and `recab update` first copies the booted root into the other root (`tools/recab/src/update.rs:368-369`). So an update keeps the 1.0 `recab`, `recab-gui` and `updater-gui` binaries for ever. `recupdate` itself is in the base (`install-tools.rhai:16-23`, `distro/builder/src/pipeline/live_tools.rs:52`), so a new recupdate does reach updated systems, and it then runs under the 1.0 recab. The 1.0 recab starts `recupdate fetch --json` with the inherited environment, shows recupdate's plain lines, passes stderr through and reports the `failed` line's error (`update.rs:122-170`, `:183-205`).

These facts decide how each part of the design reaches 1.0.

## Constraints and prior decisions

- Single owner, no CI signing: the private key is never in CI or a repository (`docs/release-engineering.md:55`, decision 5 at `:185`).
- Installed 1.0 systems exist (published 2026-11-18). Every change to the channel must stay readable by the 1.0 recupdate until those systems have moved, or the design must say exactly which machines are cut off and how they recover.
- No version switches in our own formats. Adding optional fields that old readers ignore is allowed; a second channel file or a schema 2 is not needed and is not proposed.
- Gates have an override. Text gives the fact and the way forward.
- No AI calls anywhere in this path.
- CI is quick checks only, and the repository has no unit tests. Release builds, publishing and VM scenarios run locally (`testing/install-tests`, `cargo xtask`).
- AcornOS and LevitateOS share one key folder and one recupdate; nothing here is OS-specific, and nothing adds a glibc dependency (recupdate is static musl).
- Nothing in this design needs a new recab or a new desktop app to work, because neither reaches installed systems through an update (see above). Every override that recab users need is also an environment variable that the 1.0 recab passes on.

## Options considered

**Key protection**
- *Hardware token (YubiKey PIV with Ed25519, firmware 5.7+).* Strongest, but it adds hardware the owner may not have, a PKCS#11 path, and an offline backup is still needed (the token can die). Kept as a later step (D1).
- *gpg-encrypted file.* Works today with no code (`gpg` is installed; `age` is not). Good as the interim step before any code lands, but xtask cannot read it without shelling out to gpg.
- *Dedicated offline signing machine for every publish.* Safest against a compromised dev machine, but a release and every channel refresh would need it. Too much friction for one person; used only for root-key operations, which the offline-signing flow (section 8) supports.
- *Decrypt inside xtask.* Rejected after review: xtask is built from the working tree that agents edit, so a changed xtask could copy the seed the next time the owner types the passphrase.
- **Chosen:** the seed encrypted at rest in the `age` passphrase format (scrypt). It is decrypted in memory only by a separate signer binary, built once from a reviewed commit and installed root-owned outside the repository. xtask runs that binary as an outside program and never sees the seed. Recovery works with the standard `age` CLI on any machine, so it does not depend on our code. The limit that remains is stated in section 2.

**Backup and recovery key**
- *A second equal key.* Each key could revoke the other, so whoever revokes first wins. Rejected.
- *Threshold (2 of 2) signatures.* Needs a new `.sig` format that 1.0 cannot read, and doubles the work of every publish. Rejected.
- **Chosen:** two roles. A *release key* (encrypted, on the dev machine) signs releases and channel refreshes. A *root key* (never on the dev machine) can sign everything a release key can, plus the revocation list. A release key can never revoke a root key.

**Retirement and revocation are different things**
- *Retire a key by revoking it.* Rejected after review. `verify` serves the channel, the ISO's `fetch-parts` and resumed applies. Revoking a key that signed a release still on offer breaks every ISO and every cache signed by it.
- **Chosen:** a key that is merely old is *retired*: its `.pub` leaves the next base, and nothing else changes. A key that has leaked, or may have, is *revoked* through `revoked.json`, after the releases still on offer are re-signed (section 6).

**Revocation**
- *Only remove the key from the next base.* Protects a machine only after it applies that release, and the release must still be signed by a trusted key. Needed, but not enough alone.
- *Revocation entries inside the release manifest.* Then a revoked release key's own manifests could carry a "clean" list. Rejected.
- **Chosen:** a separate small file `channels/revoked.json` signed by a root key, fetched on every online check, remembered on disk, and also shipped in the base as a floor.

**Freshness**
- *Expiry in `release.json`.* Breaks old ISOs and resumed applies (see Problem). Rejected.
- *A new channel file at a new path.* 1.0 reads only `stable.json`, so both files would have to be kept forever: a dual form. Rejected.
- *Refuse to apply an expired channel.* An expired channel that points at a genuine release is harmless to apply; refusing would block every user whenever the owner is away, and a wrong clock would block updates. Rejected.
- **Chosen:** a `channel` object (issued, expires) added only to the `stable.json` copy, signed separately. 1.0 ignores it. New recupdate warns when it is expired or older than one already seen. It never refuses because of it.

**Serial cap on the client.** Rejected; see the correction above. The serial rule moves to publish.

## Design

### 1. Keys, roles and files

Public keys stay in `distro/keys/release/` and in the image at `/usr/share/levitate/release-keys/`. The file name gives the role:

| File | Role | Signs |
| --- | --- | --- |
| `<name>.pub` | release key | releases, channel refreshes |
| `<name>.root.pub` | root key | releases, channel refreshes, `revoked.json` |
| `revoked.json` and `revoked.json.sig` | revocation floor | (root-signed data, not a key) |

A `x.root.pub` file still has the extension `.pub`, so the 1.0 recupdate trusts a root key as an ordinary key. That is correct: a root key may sign releases. The 1.0 recupdate ignores `revoked.json` in the folder (`release.rs:161` keeps only `.pub`).

Planned key set after this work (names by month of creation):
- `2026-11.pub`: today's release key. It stays the channel signer until the cut-off (section 6, "Retiring `2026-11`").
- `2026-12.pub`: a new release key, encrypted from birth (only if **D2** is yes).
- `2026-12.root.pub`: the root key.

Private halves:

| Key | Where | Form |
| --- | --- | --- |
| Release key | `~/.config/levitate/release-keys/<name>.age` on the dev machine | seed, age passphrase encryption |
| Release key backup | two USB sticks in two places, plus paper | the same `.age` file; paper: the 44-character base64 seed |
| Root key | two USB sticks in two places, plus paper; never on the dev machine's disk, never decrypted on the dev machine | `.age` file; paper seed |

Paper format, one sheet per key (written or printed on the offline machine):

```
LevitateOS release key 2026-12.root (role: root)
seed:   <44 base64 characters>
check:  <first 8 hex characters of SHA-256(seed)>
public: <44 base64 characters, must equal distro/keys/release/2026-12.root.pub>
```

The `check` value catches a typing mistake when the seed is typed back in.

### 2. One small signer binary

New crate `tools/release-key`, a static musl binary `levitate-release-key` with no network code, so it can run from a USB stick on any offline Linux live session (a LevitateOS or AcornOS ISO works).

```
levitate-release-key keygen --name NAME --role release|root --out FILE.age
levitate-release-key public FILE.age            # prints the .pub line
levitate-release-key paper FILE.age             # prints the paper sheet
levitate-release-key restore --out FILE.age     # type the seed and check; prints the public key
levitate-release-key encrypt PLAIN --out FILE.age   # one-time migration of today's plain seed
levitate-release-key sign FILE.age DATA...      # writes DATA.sig (one line) for each DATA
levitate-release-key verify DATA PUBFILE...     # exit 0 when one key verifies
levitate-release-key --version                  # the commit it was built from
```

Every command that opens a `.age` file reads the passphrase from `/dev/tty`, never from an argument or an environment variable. The decrypted seed lives only in memory and is zeroized after use. `sign` takes several files so one passphrase covers a whole publish. `keygen` refuses to write a file that already exists and refuses a passphrase shorter than 12 characters, for a root key 20. At start the binary sets `PR_SET_DUMPABLE` to 0, so another process of the same user cannot ptrace it or read its memory. Libraries: `ed25519-dalek` (already used by xtask), `age`, `rpassword`, `zeroize`.

**Where the signer comes from.** The owner builds it once from a reviewed, pushed commit in a clean worktree (`cargo build --release --locked -p release-key`), reads the diff since the last reviewed commit, and installs it with `sudo install -o root -g root -m 0755 … /usr/local/bin/levitate-release-key`. A copy goes on each USB stick for the offline machine. It is rebuilt only when the crate changes, which should be rare.

**Remaining limit (in `docs/release-keys.md`).** Someone with a shell as the owner's user cannot change the installed signer and cannot read its memory. They can still show a fake passphrase prompt in the owner's terminal, or change xtask so it asks the signer to sign other bytes than the owner thinks. The second one is caught: publish verifies and reads back exactly what it uploads, and the signer prints the SHA-256 of each file it signs, which publish prints too. The first one is not caught. Only a hardware token (D1), whose secret never leaves the device, removes it.

### 3. xtask signing

- `signing_key` (`xtask/src/tasks/release.rs:95-111`) is removed. xtask never reads a private key. Each signing step writes the exact bytes to a file and runs `/usr/local/bin/levitate-release-key sign <key.age> <files>`. Before that, xtask checks that the signer is owned by root and not writable by group or others, and prints its `--version`. Otherwise it stops with the fact and the fix: "`<path>` is not a root-owned signer; build it from a reviewed commit and install it as in docs/release-keys.md". Override: `--signer PATH` (for a recovery from a USB stick).
- A plain seed is refused by the signer with the fact and the fix: "`<path>` holds a key in clear text; encrypt it with `levitate-release-key encrypt`". Override: `--allow-plain-key` (for a recovery where only the paper seed exists and the owner chooses to type it into a file).
- `keygen` in xtask is removed; `levitate-release-key keygen` replaces it (nothing old stays).
- xtask keeps in-process code only for public-key work: verify, fill `keys`, read back. That code uses `ed25519-dalek` directly and touches no secret.
- `--key` and `LEVITATE_RELEASE_KEY` stay; they now name the `.age` file. Default when neither is set: the single `*.age` file in `~/.config/levitate/release-keys/`, refused when there are several.

### 4. Manifest additions

All new fields are optional for serde, so 1.0 ignores them. The new recupdate requires none of them to accept a release; it uses `channel` for the freshness warning only.

In every `release.json` (written by the build, filled by publish):

```json
"source": {
  "commit": "<superproject HEAD>",
  "dirty": false,
  "submodules": { "tools/recupdate": "<sha>", "recipes": "<sha>", "...": "..." }
},
"keys": [
  { "name": "2026-11", "role": "release", "key": "<base64>" },
  { "name": "2026-12.root", "role": "root", "key": "<base64>" }
]
```

`keys` is what this release's base trusts, read by publish from `base.tar.zst`. It lets anyone, and the next publish, see which keys systems on this release accept.

Only in the channel copy `channels/<os>/stable.json`:

```json
"channel": {
  "name": "stable",
  "issued": "2026-12-20T10:00:00Z",
  "expires": "2027-02-03T10:00:00Z"
}
```

`stable.json` is now the filled `release.json` object plus `channel`, serialized again and signed on its own. Its bytes differ from the release asset `release.json`; both are signed. `recupdate fetch` already stores the channel bytes and signature as the cache's `release.json` (`fetch.rs:99-101`) and `recipe --system apply-release` ignores the extra field, so nothing downstream changes.

### 5. Signature files

A `.sig` file may hold one or more lines, each a base64 64-byte Ed25519 signature. A file is accepted when at least one line verifies with a key that is trusted and not revoked. One line is the normal case and stays readable by 1.0. Several lines are used only for files no 1.0 recupdate reads: the channel after the cut-off, and re-signed release assets of releases newer than 1.0. Publish refuses a two-line `.sig` on `stable.json` until the cut-off date is set in `distro/keys/release/README.md`.

### 6. Revocation

File `channels/revoked.json` (+ `.sig`) in `LevitateOS/releases`, one for both OSes, fetched from `https://raw.githubusercontent.com/LevitateOS/releases/main/channels/revoked.json` (test override `RECUPDATE_REVOCATION_URL`):

```json
{
  "schema": 1,
  "serial": 2,
  "date": "2027-03-01T00:00:00Z",
  "revoked": [
    { "name": "2026-11", "key": "<base64>", "reason": "copied off the dev machine on 2027-02-27" }
  ]
}
```

**What goes in it.** Only keys that have leaked or may have. A key that is merely old is retired by dropping its `.pub` from the next base (see "Retiring `2026-11`" below). It never goes into `revoked.json` while a release it signed is still on offer, unless that release is first re-signed (see "Before a revocation").

Rules in recupdate:
1. Only a signature by a `*.root.pub` key counts for this file. A revoked.json signed by a release key is ignored and named in the report.
2. An entry naming a root key is ignored. Root keys change only through a release.
3. The effective revoked set is the union of: the base floor (`/usr/share/levitate/release-keys/revoked.json`), the last accepted file remembered in `/var/lib/recupdate/revoked.json`, and the file fetched now. A fetched file with a lower `serial` than the remembered one is ignored and named in the report.
4. A newly accepted file is written atomically to `/var/lib/recupdate/revoked.json` before the channel is verified.
5. An online check *succeeds* when a file is fetched and accepted. HTTP 404 counts as success only when neither the base floor nor the remembered file exists (a machine that has never known a list). Once a floor exists, the published file must exist too: a 404 then means the file was deleted, and the check counts as not made. Any other failure (offline, 5xx, bad signature) also means the check was not made.
6. The revoked set is applied in `verify`, so on every path: channel, `fetch-parts` and resume.
7. Which paths *need* an online check:
   - `check` and `notice`: never. They go on with the floor and the remembered set and report `"revocations": "unchecked"` when the online check failed.
   - `apply` and `fetch` (the channel path, also what `recab update` runs): yes. They refuse when the check could not be made. Message: "could not check the list of withdrawn release keys (`<reason>`); connect to the network and run this again, or pass --skip-revocation-check (or set RECUPDATE_SKIP_REVOCATION_CHECK=1) to go on with the list this computer last saw (`<date>`)". This is the override. The variable exists so the 1.0 recab, which cannot pass a new flag, still gets the override: it passes its environment on (`tools/recab/src/update.rs:184-186`).
   - `fetch-parts --from DIR` (the installer's offline path, `recsetup --parts-from`, `plan.rs:206-214`) and the resume of an interrupted apply (`verify_fetched`): no. They use the floor and the remembered set, try the online file only when they use the network anyway, and print "checked against the list of withdrawn keys dated `<date>`". recsetup needs no change.
   - `fetch-parts` without `--from`: tries the online file, and on failure goes on with the floor, printing the date of the list it used.
8. A signature from a revoked key is refused on every path. Message: "`<file>` is signed by the release key `<name>`, which was withdrawn on `<date>` (`<reason>`). Download a current ISO, or run `recupdate fetch` again to get the re-signed release. If you are sure this file is genuine, pass --trust-revoked-key `<name>` (or set RECUPDATE_TRUST_REVOKED_KEY=`<name>`)." The override takes one key name, never "all", and prints a warning on every use.

**Before a revocation** (in the runbook, section 10). Every release still on offer whose base trusts a key other than the one being revoked is re-signed first: its `release.json.sig` gets a line from a trusted key (the root key, or the new release key), with `cargo xtask release resign <tag>` (section 8). Then ISOs of those releases keep installing, and resumed applies keep working after a fresh fetch. A release whose base trusts *only* the revoked key (1.0 trusts only `2026-11`) cannot be re-signed in any way it accepts. Its ISO stops installing on new recupdates only; the 1.0 ISO carries the 1.0 recupdate, which knows no revocation, so it keeps installing. Its machines are covered by the bridge copy below or by a reinstall.

The limit, stated plainly in SECURITY.md: a machine that applies a release signed by a stolen key before it sees the revocation is compromised, because that release can change its keys. Revocation protects machines that check before they apply. The attacker also needs to serve the channel from `raw.githubusercontent.com`, which needs write access to `LevitateOS/releases` or a TLS-intercepting network. `revoked.json` itself has no expiry, because only the offline root key can sign it; an attacker with write access can serve an older genuine list to a machine that never saw the newer one. That machine still gets the base floor of its release.

### 7. Channel freshness

`load_channel` (`release.rs:186-207`) keeps its accept rules (signature, schema, OS, serial). After that it computes a staleness verdict:

- `channel` missing: stale, reason "the channel carries no expiry date". This covers the 1.0-era channels until the first refresh.
- `now > channel.expires`: stale, reason "the channel expired on `<date>`".
- `channel.issued` older than the newest `issued` this machine has seen for this OS: stale, reason "this computer saw a newer channel, issued `<date>`".

The newest `issued` is remembered in `/var/lib/recupdate/channel-seen.json` per OS, together with the name of the key that signed it. The value only moves forward, with two exceptions so it cannot be poisoned:
- an `issued` later than now plus one day is never remembered, and the channel is reported as stale with reason "the channel claims to be issued on `<date>`, after this computer's clock";
- a remembered value whose signer is now revoked is dropped.

Staleness is a warning, never a refusal. `check --json` gains:

```json
"channel": {
  "issued": "2026-12-20T10:00:00Z",
  "expires": "2027-02-03T10:00:00Z",
  "signer": "2026-11",
  "stale": null | { "reason": "...", "since": "..." }
},
"revocations": "checked" | "unchecked"
```

`notice` writes the same into `available.json`. When the channel downloads but fails to verify (signature, revoked key, schema, OS or serial), `notice` also writes `"channel": { "error": "<one line>" }` instead of leaving the old file (today it leaves the old file and exits 0, `check.rs:111-119`). Being offline or getting a 5xx is *not* an error: that is the normal "no check this time" case (`check.rs:86-93`). It keeps the old report and records only the time of the last attempt, in the fields topic 15 defines for OS-39 (`checked_at` and `last_check`, `15-mutable-updates-and-updater.md:243-256`). Land the two report changes together.

Text for the user:

> The update channel was last signed on 20 December 2026 and expired on 3 February 2027. Newer releases may be hidden from this computer. If this computer's clock is wrong, fix it first. Otherwise see https://levitateos.org/security/channel for the current release and how to check it.

Where the user sees it, on systems already installed:
- `recupdate check` prints it (recupdate is in the base, so this reaches every updated system);
- `recab update` (1.0 recab) shows it, because recupdate prints it as a plain line, which recab passes on (`update.rs:159-160`);
- `recupdate notify-user` (in the base, `tools/recupdate/src/notify.rs`) sends one desktop notification per new stale reason or error, just as it does per new serial today.

The Updater and the Recab app would show it in their windows only after a change to `tools/gui/kit/release.cpp` and `tools/gui/updater/window.cpp`. Those apps are not in the base, so that part reaches new installs only (or systems that get the apps another way, once the cross-cutting decision on recab and the apps in the base is made, `README.md:395`). The notification covers the gap.

The owner keeps channels fresh with:

```
cargo xtask release refresh all     # both OSes, one passphrase prompt
```

It downloads the current `stable.json`, verifies it against the committed keys, checks that everything but `channel` is unchanged, writes a new `issued` and `expires` (issued + 45 days, **D4**), signs, pushes, and reads the result back from the raw URL. `cargo xtask release status` prints, per OS, the channel's serial, signer, issued and expires, the days left, and the bridge URL for 1.0 machines once a cut-off is set; it exits 1 when fewer than 10 days are left.

### 8. Publish pipeline

`cargo xtask release publish <distro> [--key FILE.age] [--dir DIR] [--dry-run] [--allow-dirty] [--allow-serial-gap] [--prepare DIR | --signatures DIR]`, steps in order, each printing `[ok]` or `[fail]` as today:

1. **manifest**: as today (`fill_manifest`, `:384-528`), plus: read `usr/share/levitate/release-keys/*` from `base.tar.zst` and fill `keys`; refuse a base with no key.
2. **provenance** (OS-29): `source` must be present. Refuse when `source.dirty` is true unless `--allow-dirty`; the flag never changes the manifest, so `dirty: true` stays visible in the signed file. Refuse when `source.commit` is not on `origin/main` of the superproject, or a recorded submodule commit is not on its remote ("push it first; the published release must point at source anyone can fetch").
3. **serial** (OS-27): read the current `channels/<os>/stable.json`. Require `new == old + 1`; `--allow-serial-gap` allows `new > old + 1`. `new <= old` is always refused (republishing a serial the channel already points at is `refresh`, not `publish`).
4. **sign**: write `release.json` and the channel copy `stable.json` (manifest plus `channel`), and sign both in one signer call (one `.sig` line each).
5. **verify** (OS-28), for both files: the signature must verify with (a) a key listed in this manifest's `keys` (what the medium and the updated systems trust; the installer's `fetch-parts` checks with the medium's keys) and (b) a key that systems on the current release trust: the key that verifies the current `stable.json`, or any key in the current manifest's `keys`. The signing key must not be in the current `revoked.json`. For the first publish after 1.0, rule (b) passes through the key that signed the 1.0 channel, the real `2026-11.pub` from the published `levitateos-1` and `acornos-1` bases; no special case is needed.
6. **upload** (OS-27): list remote assets with `gh api repos/LevitateOS/releases/releases/tags/<tag>` and read each asset's `digest` (`sha256:...`). Skip only when the digest equals the local SHA-256. When the digest field is missing, upload again with `--clobber`. When the channel already points at this serial, refuse any upload into the tag: its assets are frozen once systems can see them (`release resign` is the one exception, below).
7. **check assets**: list the remote assets again and require every digest to match the manifest.
8. **channel**: commit and push `stable.json` and its `.sig` as today (`:633-682`).
9. **read back**: fetch `stable.json` and `.sig` from the raw URL (retry up to 5 minutes for GitHub's cache) and verify with the committed keys exactly as recupdate does. On failure print the raw URL and the fact; the release is published but the channel may not be visible yet.

`--dry-run` runs steps 1 to 5 and prints what steps 6 to 9 would upload and push. Nothing leaves the machine.

**Offline signing** (for the root key, and for anyone who wants to sign on another machine):
- `--prepare DIR` runs steps 1 to 3, writes the exact bytes of `release.json` and `stable.json` into `DIR` with a `SHA256SUMS` file, and stops. The owner carries `DIR` to the offline machine and runs `levitate-release-key sign root.age DIR/release.json DIR/stable.json`, which prints each SHA-256.
- `--signatures DIR` reads the same bytes and the `.sig` files back, checks the bytes are unchanged and that a fresh run of steps 1 to 3 gives the same bytes, and continues at step 5. The `issued` date is set at `--prepare` time; `--signatures` refuses when it is older than 7 days.
- `refresh --prepare DIR` and `refresh --signatures DIR` work the same way.

`cargo xtask release resign <tag> [--prepare DIR | --signatures DIR]` downloads the tag's `release.json` and `.sig`, adds one signature line from the chosen key (or replaces the line when the old key is about to be revoked and the release's own base trusts the new key), verifies the result with a key in that release's `keys` that is not revoked, uploads only `release.json.sig`, and reads it back. The `release.json` bytes never change. With `--bridge`, it also uploads `bridge.json` and `bridge.json.sig`: a byte copy of `release.json` with a one-line `.sig` by the key the 1.0 bases trust (see "Retiring `2026-11`").

`cargo xtask release revoke --add NAME [--reason TEXT]` writes the next unsigned `revoked.json` to the current directory and prints the offline signing command. Before it writes, it lists every release on offer whose `release.json.sig` has no line from a key other than `NAME`, and refuses until each is re-signed with `release resign` (override `--leave-unsigned TAG`, for a release whose base trusts only `NAME`). `cargo xtask release revoke --publish FILE` verifies `FILE.sig` against a committed root key, checks `serial` is higher than the published one, pushes `channels/revoked.json` (+ `.sig`), copies both into `distro/keys/release/` for the next base, and reads them back.

### 9. Build provenance

`update_release.rs` gains a `source` block next to `recipes.revision` (`:334`):
- the superproject `git rev-parse HEAD`;
- `git submodule status --recursive` commits;
- `dirty`: `git status --porcelain --untracked-files=no` in the superproject and each submodule is non-empty, or any submodule is checked out at a commit other than the recorded one.

The facts are read when the release build starts and again at the release step; if they differ, the build fails with "the source changed during the build (`<what>`); build again from a tree nobody else is changing". A dirty tree fails the release build (`update_release.rs:413-420` turns from a warning into a refusal) unless `cargo xtask build release <distro> --allow-dirty`, which records `dirty: true`. Since other sessions stage files in the main checkout at any time, the runbook says: build releases from a clean worktree.

### 10. Key ceremonies and runbooks

Kept in a new `docs/release-keys.md`, summarized in `SECURITY.md`.

**Step 0, today, no code (owner):**
1. Write the current seed of `release.key` on paper with the `check` value (compute it with `sha256sum`).
2. `gpg --symmetric --cipher-algo AES256 release.key` onto two USB sticks; store them in two places.
3. Take the write right on `LevitateOS/releases` away from the everyday `gh` login that agent sessions share (**D11**).
4. Keep the plain file only until the signer lands; then encrypt it with `levitate-release-key encrypt` and `shred` the plain file.

**Signer install (once, and after each change to `tools/release-key`):** build from a reviewed, pushed commit in a clean worktree; install root-owned at `/usr/local/bin/levitate-release-key`; copy it to each USB stick (section 2).

**Root key ceremony (once):** boot a LevitateOS or AcornOS ISO with the network unplugged, run `levitate-release-key keygen --role root` from a USB stick, write the `.age` file to two sticks, print or write the paper sheet, copy only the `.pub` line back. Same ceremony for a new release key if **D2** is yes, except its `.age` file also goes to the dev machine.

**Backup drill (once a year, and after each ceremony):** on the offline machine, `levitate-release-key restore` from the paper sheet; the printed public key must equal the committed `.pub`. Record the date in `docs/release-readiness.md`.

**Release key stolen or suspected.** Assume the GitHub credentials of the same user are gone too.
1. Secure GitHub first, from a machine that is not the dev machine: revoke every `gh` and personal access token of the account, rotate its SSH keys, check the collaborators and deploy keys of `LevitateOS/releases` and remove what is not known, turn on branch protection for `main` if it is off, and check that `channels/` and the release assets are what the owner published (publish's read-back can be run with `release status`).
2. Clean or rebuild the dev machine before it touches a key again.
3. New release key ceremony, offline.
4. Re-sign every release still on offer with the root key, offline: `release resign <tag> --prepare`, sign on the offline machine, `release resign <tag> --signatures`.
5. Revoke, offline: `release revoke --add <name>` (prepared on a clean machine), sign with the root key offline, `revoke --publish`.
6. Build the next release with the new `.pub` and without the old one; `publish --prepare`, sign with the root key offline (the new key is not trusted yet), `publish --signatures`.
7. Publish a GitHub security advisory and a website note with the date of the suspected leak and the serials that are genuine.
8. Machines that applied a release signed by the stolen key after the leak must be reinstalled. Machines whose base trusts only the stolen key (1.0 while `2026-11` is the key) cannot be protected by revocation; they need a reinstall from a current ISO.

**Release key lost (disk failure):** restore from a USB stick or paper. If every copy is gone, sign the next release with the root key (offline flow) and add a new release key in it.

**Root key lost:** a release signed by the release key adds a new root key from a fresh ceremony. Both keys lost: no installed system can receive another update; reinstall.

**GitHub account taken over:** the attacker can delete or freeze releases but cannot sign. Frozen channels show the stale warning after `expires`. Deleting `revoked.json` makes `apply` refuse on machines that know a floor (rule 5), with the override. Recover the account as in step 1 above, then `release refresh all` and, if needed, `revoke --publish` the last list again.

## Changes by component

| Component | Change |
| --- | --- |
| `tools/release-key/` (new) | Static musl crate and binary: keygen, public, paper, restore, encrypt, sign (several files, prints SHA-256), verify, `--version`; age format, passphrase from `/dev/tty`, zeroize, `PR_SET_DUMPABLE` 0. Installed root-owned outside the repository. |
| `xtask/src/tasks/release.rs` | Remove `signing_key` and `keygen`; sign by running the installed signer (`--signer`, `--allow-plain-key`); `publish` steps 1-9 of section 8 (`keys`, provenance, serial rule, verify, digest-based upload, frozen assets, channel object, read-back); `--prepare` / `--signatures`; new `refresh`, `status` (with bridge URL), `resign` (with `--bridge`), `revoke`; `--dry-run`. |
| `xtask` build command | Pass `--allow-dirty` to the release step. |
| `distro/builder/src/update_release.rs` | `source` block; dirty tree fails; start/end comparison (`:395-421`, `:320-335`). |
| `distro/builder/src/recipe/tools.rs:921-978` | Copy `*.pub` and `revoked.json`(+`.sig`) into recupdate's tree. |
| `distro/builder/os-recipes/install-tools.rhai:186-190` | Accept `revoked.json` and `revoked.json.sig` besides `.pub`. |
| `distro/keys/release/` | Add `2026-12.root.pub`, optionally `2026-12.pub` (D2), `revoked.json` + `.sig` (root-signed, empty list, serial 1). README: roles, file names, retire versus revoke, the cut-off date once set. |
| `tools/recupdate/src/release.rs` | Keys with roles; multi-line `.sig`; revoked set (floor, remembered, fetched) applied in `verify`; 404 rule; optional `channel`, `keys`, `source` in `Manifest`; staleness in `load_channel` with clock and signer guards; `channel-seen.json`; env `RECUPDATE_REVOCATION_URL`, `RECUPDATE_SKIP_REVOCATION_CHECK`, `RECUPDATE_TRUST_REVOKED_KEY`. |
| `tools/recupdate/src/check.rs` | Report `channel` and `revocations`; `notice` records verification errors (not offline) and staleness in `available.json`, together with topic 15's `checked_at`; CLI line for a stale channel. |
| `tools/recupdate/src/notify.rs` | One notification per new stale reason or channel error. |
| `tools/recupdate/src/apply.rs`, `fetch.rs`, `main.rs` | Online revocation check required for `apply` and `fetch` only; `fetch-parts` and resume use floor and remembered list and print its date; `--skip-revocation-check`, `--trust-revoked-key`; stale warning printed as a plain line before applying. |
| recab, recsetup | No change. The overrides are environment variables, which the 1.0 recab passes on; recsetup's `--parts-from` path needs no online check. |
| `tools/gui/kit/release.cpp`, `tools/gui/updater/window.cpp` | Parse `channel` and show the stale or error text with the link. Reaches new installs only (the apps are not in the base). |
| `SECURITY.md`, `docs/releases-repo/SECURITY.md` | Keys, roles, retire versus revoke, revocation file, what revocation can and cannot do, compromise summary. |
| `docs/release-engineering.md` §2, §4, §10 | Roles, `channel` object, `revoked.json`, multi-line `.sig`, new report fields, new env overrides, bridge copy. |
| `docs/release-keys.md` (new) | Signer install, ceremonies, drill, offline signing, runbooks of section 10, the signer's remaining limit. |
| `LevitateOS/releases` | `channels/revoked.json`(+`.sig`); branch protection on `main`; weekly expiry reminder workflow (D7). |
| Website | `/security/channel`: current serial per OS, how to verify a channel by hand, what the stale warning means, the 1.0 bridge command with its exact URL once a cut-off is set. |

## Installed 1.0 systems

What reaches them without any update, because 1.0 ignores unknown fields and reads one-line `.sig` files:
- channels with `channel`, `keys` and `source` fields;
- the stricter publish checks (they act on the owner's machine only).

What reaches them only by applying the next release (the first release published after this lands; call it 1.1):
- the root key and, with D2, the new release key: they are in 1.1's base. **1.1 must be signed by `2026-11`**, the only key 1.0 trusts;
- the new recupdate (revocation, staleness, multi-line `.sig`, notifications), because recupdate is in the base;
- the revocation floor in the base.

What does not reach them through any update: changes in recab, the Recab app and the Updater, which stay at 1.0 (see Problem). This design needs none of those changes. The Updater's window text is the only part that 1.0 systems do not get; the desktop notification and the CLI carry the same text.

The bridge period and its risk:
- Until a machine applies 1.1, it trusts only `2026-11`. If `2026-11` leaks before then, revocation cannot protect that machine. The fix for it is a reinstall from a new ISO. SECURITY.md says this.
- While 1.0 machines must still be served, the channel stays signed by `2026-11` alone, with one `.sig` line.

**Retiring `2026-11`** (only if **D2** is yes). Retirement does not use `revoked.json`.
1. 1.1 ships `2026-11.pub`, `2026-12.pub` and `2026-12.root.pub`. It is signed by `2026-11`.
2. On the cut-off date (set in `distro/keys/release/README.md` and announced in the 1.1 notes and on the website), the next release drops `2026-11.pub` from its base, and the channel is signed by `2026-12`. `2026-11` is not revoked. So the 1.1 ISO, whose medium `release.json` is signed by `2026-11` and whose base still trusts it, keeps installing, and resumed applies keep working.
3. A 1.0 machine that did not update before the cut-off fails the channel's signature check. Its `notice` stays silent (1.0 behaviour), so the website and release notes carry the date. It can still reach the bridge release by hand, because that release's own asset `release.json` is signed by `2026-11` and never expires. `cargo xtask release status` and the website print the exact URL; the bridge release is "the first release whose base ships `2026-12.pub`", whatever its serial:

   ```
   sudo env RECUPDATE_CHANNEL_URL=https://github.com/LevitateOS/releases/releases/download/<os>-<bridge serial>/release.json recupdate apply
   sudo env RECUPDATE_CHANNEL_URL=https://github.com/LevitateOS/releases/releases/download/<os>-<bridge serial>/release.json recab update
   ```

   After that it trusts the new keys and follows the channel again. The VM scenario below proves this command before the cut-off is announced.
4. Revoking `2026-11` later is a separate step (**D12**). If it is ever revoked, first `release resign <bridge tag> --bridge`: the bridge release's `release.json.sig` gets a `2026-12` line in place of the `2026-11` line (its base trusts `2026-12`, so its ISO keeps installing), and the tag gains `bridge.json` + `bridge.json.sig`, a byte copy signed by `2026-11` alone for 1.0 machines. The bridge command then names `bridge.json` instead of `release.json`. The 1.0 recupdate fetches `<url>.sig` for any file name, and the manifest names the assets itself, so this works with no 1.0 change. The 1.0 ISO is never re-signed and keeps installing, because its recupdate knows no revocation.

AcornOS has no tested update path yet (OS-13). The same steps apply, but the AcornOS 1.1 update must pass its scenario before the cut-off is announced for AcornOS.

## Verification

All local, no CI product builds, no unit tests. Each new check is a scenario or CLI run in `testing/install-tests` or `cargo xtask`, and each starts with a fail-before step on today's code where one exists.

1. **`channel-trust`** (new host scenario, no VM; in `testing/install-tests` next to `channel.rs`, reusing its local HTTP server and throwaway keys). Runs the built recupdate binary with `RECUPDATE_CHANNEL_URL`, `RECUPDATE_REVOCATION_URL`, `RECUPDATE_KEYS_DIR`, `RECUPDATE_RELEASE_FILE`, `RECUPDATE_STATE_DIR`. Fail-before: on today's recupdate, the "revoked key" and "bad signature" cases must show the old behaviour (accepted, and silent `notice`). Cases:
   - fresh channel: accepted, `stale: null`;
   - expired channel: accepted, `stale.reason` names the date, `notice` exits 0;
   - channel issued before one already seen: stale;
   - channel issued far in the future: stale with the clock reason, not remembered; the next genuine channel is not stale;
   - remembered `issued` signed by a key that is then revoked: dropped;
   - channel without `channel`: stale;
   - channel signed only by a revoked key: refused; accepted with `--trust-revoked-key NAME` and with `RECUPDATE_TRUST_REVOKED_KEY`, with a warning;
   - two-line `.sig`, one revoked and one good key: accepted;
   - `revoked.json` signed by a release key: ignored and reported;
   - `revoked.json` with a lower serial than remembered: ignored;
   - `revoked.json` naming a root key: entry ignored;
   - release signed by a root key: accepted;
   - revocation URL unreachable: `check` says `unchecked`, `fetch` refuses, `fetch --skip-revocation-check` and `RECUPDATE_SKIP_REVOCATION_CHECK=1 fetch` go on;
   - revocation URL 404 with no floor: checked; 404 with a floor: `fetch` refuses;
   - `fetch-parts --from DIR` with the network off: succeeds with the floor and prints its date;
   - resume (`verify_fetched`) with the network off: succeeds;
   - bad signature: `available.json` carries `channel.error`; network off: no `channel.error`, old report kept.
2. **`channel-compat-1.0`** (new host scenario). Extract `usr/bin/recupdate` from the published `levitateos-1` and `acornos-1` `base.tar.zst`, run `check --json` against a channel written by the new publish code (with `channel`, `keys`, `source`) signed by a throwaway key placed in its key folder, with a `revoked.json` in that folder too. Must report the update. Run it against a two-line `.sig` and require refusal, which proves why publish keeps one line during the bridge. Run it against a `bridge.json` URL and require success. Also check, with no throwaway key, that the real `2026-11.pub` in those bases verifies the signature of the 1.1 `release.json` (this catches a break in the real 1.0 trust path that a throwaway key would hide).
3. **Old recab, new recupdate** (part of `update-bridge`): the 1.0 `recab update` on a 1.1-era machine with the revocation URL unreachable must refuse with recupdate's message, and go on with `RECUPDATE_SKIP_REVOCATION_CHECK=1`.
4. **`release publish --dry-run`** on a real release folder, plus negatives: wrong key file (fails at verify), dirty tree (fails at provenance), `new == old` and `new == old + 2` (fail at serial; the second passes with `--allow-serial-gap`), plain seed file (refused; passes with `--allow-plain-key`), signer not root-owned (refused; passes with `--signer`). And `--prepare` then `--signatures` with signatures made by the installed signer on a throwaway key: the bytes match and publish reaches step 5.
5. **`update-bridge`** (new VM scenario, libvirt session domain, both install modes, both OSes once OS-13 exists): install the 1.0 ISO, serve a local 1.1 signed by a throwaway "old" key that also ships a "new" key, apply through the normal channel; then serve a channel signed only by the "new" key and check the updated machine follows it; then on a fresh 1.0 install run the bridge command of the previous section against the 1.1 release asset and against `bridge.json`. Then boot the 1.1 ISO with the "old" key retired (not revoked) and install with the default set: must succeed. Then revoke the "old" key after `resign`, and install from the 1.1 ISO again, online and with `--parts-from`: must succeed.
6. **Owner drill**: `levitate-release-key restore` from each paper sheet on an offline live session; public keys match the committed files. Recorded in `docs/release-readiness.md`.
7. **First real publish after landing**: `release status` shows both channels with a future `expires`, signer `2026-11`; the read-back step passed.

## Owner decisions

- **D1 Where the release key lives.** Recommended: `age`-encrypted seed on the dev machine, decrypted only by the root-owned signer binary, passphrase typed per publish or refresh. Revisit a hardware token (YubiKey PIV Ed25519) later; it would replace only the signer's decrypt-and-sign step, and it is the only fix for a fake passphrase prompt.
- **D2 Retire `2026-11`.** It sat in clear text for three weeks on a machine where agents run shell commands. Recommended: yes. Ship `2026-12` in 1.1, keep signing with `2026-11` until a cut-off date 90 days after 1.1 (or the 1.0 end-of-support date if the support policy sets one earlier), then drop `2026-11.pub` from the next base and sign with `2026-12`. Retiring does not revoke. If no: keep `2026-11` as the release key, encrypted, and skip the cut-off; the root key still gives a recovery path.
- **D3 Root key count and storage.** Recommended: one root key; `.age` file on two USB sticks plus paper, kept in two different buildings. The release key's backup goes on the same media.
- **D4 Channel lifetime.** Recommended: `expires` = issued + 45 days; refresh monthly with `release refresh all`.
- **D5 Expired channel.** Recommended: warn only, never refuse.
- **D6 Revocation check before apply.** Recommended: an online check is required for `apply` and `fetch` only, with `--skip-revocation-check` / `RECUPDATE_SKIP_REVOCATION_CHECK=1` as the override; `fetch-parts` and resume use the floor and the remembered list.
- **D7 Expiry reminder.** Recommended: a weekly workflow in `LevitateOS/releases` that only reads `stable.json` and fails when fewer than 10 days are left, so GitHub emails the owner. It builds nothing.
- **D8 Root key may sign releases.** Recommended: yes, for recovery only, always through the offline flow; the runbook uses it only when the release key is revoked or lost, and for `resign` before a revocation.
- **D9 Dirty builds.** Recommended: the release build and publish refuse a dirty tree; `--allow-dirty` goes on and records `dirty: true` in the signed manifest.
- **D10 Serial rule.** Recommended: exactly old + 1; `--allow-serial-gap` for a deliberate skip.
- **D11 GitHub push rights for releases (new).** Recommended: remove write access to `LevitateOS/releases` from the everyday `gh` login that agent sessions share. Publish uses a fine-grained token scoped to that one repository (contents and releases write), kept `age`-encrypted next to the release key and passed as `GH_TOKEN` to the publish command only. Turn on branch protection for `main` there.
- **D12 Revoke `2026-11` after the cut-off (new).** Recommended: no revocation while there is no sign of a leak; it is retired by D2 and leaves every base after the cut-off. Revoke it (with `resign --bridge` first) only on a sign of a leak, or at the 1.0 end of support, whichever comes first.
- **D13 Override for a revoked key (new).** Recommended: yes, `--trust-revoked-key NAME` / `RECUPDATE_TRUST_REVOKED_KEY`, one name at a time, with a warning on every use, because every gate has an override.

## Dependencies and size

- Needs: the topic that publishes the next releases (LevitateOS 1.1 relock, LEV-03; AcornOS serial 2, ACO-01/ACO-04). The new keys and the new recupdate only reach installed systems through that release, and it must be signed by `2026-11`.
- Needs before the AcornOS cut-off: the update-proof topic (OS-13 AcornOS update scenario, OS-14 Updater run).
- Works with: topic 15 (OS-39 reporting offline, OS-31 cache cleanup) because `check.rs`, `notify.rs` and `available.json` change in both; land them in one pass to avoid two changes to the report shape. Topic 03 (X-01 support policy) sets the 1.0 end date used for the cut-off and for D12; its update scenario should also run against the real `2026-11.pub` path (Verification item 2). The cross-cutting decision on shipping recab and the apps in the base (`README.md:395`) decides when the Updater's window text reaches installed systems; nothing else here waits on it.
- Unblocks: the Recipe supply-chain topic (REC-01, REC-02, REC-03/OS-11 signed catalog and standalone packages) can reuse `levitate-release-key`, the role model, the offline flow and the `.age` handling instead of inventing its own. Topic 12 phase 2 (Secure Boot) needs this key custody. OS-30 (Ed25519 and advisory checks in CI) can run `channel-trust` as a quick host scenario.
- Size: **L**. Code is M (signer, publish steps and offline flow, recupdate revocation and staleness, notification and GUI text); the owner ceremonies, the bridge release and the cut-off make it L.

## Review response

One reviewer, verdict "accept with changes". 9 points: 9 accepted, 0 declined. Both uncovered findings are now covered.

- **Major: revoking `2026-11` at the cut-off breaks fetch-parts on the 1.1 ISO and resumed applies, and conflicts with the bridge asset.** Accepted. The claim holds: `load_medium_release` and `verify_fetched` both call `verify` (`tools/recupdate/src/release.rs:228-277`, `:315-331`, `:281-310`). Retirement now only drops the `.pub` from the next base and never revokes (section 6 "What goes in it", "Retiring `2026-11`" step 2). Revocation, if ever needed, first re-signs offered releases with `release resign`, and gives 1.0 a separate `bridge.json` signed by `2026-11` (step 4, section 8). `release revoke --add` refuses while an offered release has no other signature. New D12. Scenario 5 installs from the 1.1 ISO after retirement and after revocation.
- **Major: a required online revocation check breaks offline `recsetup --parts-from` installs and offline resume.** Accepted. Confirmed at `tools/recstrap/src/bin/recsetup/plan.rs:206-214` and `request.rs:157-160`. `fetch-parts` and resume now never need the online file; they use the floor and the remembered list and print its date (section 6 rule 7). recsetup needs no change. Scenario 1 adds offline cases; scenario 5 adds a `--parts-from` install.
- **Major: no offline-signing flow, yet the runbook needs the root key to sign.** Accepted. New `--prepare DIR` / `--signatures DIR` on `publish`, `refresh` and `resign` (section 8). The runbook uses them for every root-key signature (section 10, steps 4-6), and D8 says the root key signs only that way.
- **Major: decryption runs in xtask built from the agent-edited tree.** Accepted. xtask no longer decrypts. A separate signer, built from a reviewed commit and installed root-owned at `/usr/local/bin/levitate-release-key`, does it; xtask checks its owner and mode and runs it as an outside program (sections 2 and 3). The claim "agents cannot type the passphrase" is gone. The remaining limit (a fake prompt in the owner's terminal) is stated in section 2 and `docs/release-keys.md`; D1 names the hardware token as the fix.
- **Major: the runbook leaves out the GitHub credentials, and a 404 on `revoked.json` counts as checked.** Accepted. Step 1 of the stolen-key runbook now secures GitHub; Step 0 removes the release push right from the agent-shared login (new D11). A 404 counts as checked only on a machine that has never known a list; once a floor exists it means "not checked" (rule 5).
- **Minor: a refusal because of a revoked key has no override.** Accepted. `--trust-revoked-key NAME` / `RECUPDATE_TRUST_REVOKED_KEY`, one name, warning on every use (rule 8, new D13).
- **Minor: a future `issued` poisons `channel-seen.json`.** Accepted. An `issued` later than now plus one day is never remembered, and the remembered value carries its signer and is dropped when that key is revoked (section 7).
- **Minor: `channel.error` would fire whenever the machine is offline.** Accepted. Only verification failures write `channel.error`; offline keeps the old report and updates topic 15's `checked_at` / `last_check` (section 7, `check.rs:86-93`).
- **Minor: the bridge command assumes serial 2.** Accepted. The runbook names "the first release whose base ships `2026-12.pub`", and `release status` and the website print the exact URL (section 7, "Retiring `2026-11`" step 3).
- **Uncovered: OS-01's shared GitHub push credentials.** Covered by Step 0 item 3, runbook step 1 and D11.
- **Uncovered: OS-10's stolen-key runbook cannot run without offline signing.** Covered by the offline flow in section 8.
- **Brief fact: recab ships outside the base.** Checked: recsetup copies `/usr/bin/recab` from the medium (`plan.rs:20-22`, `:630-640`) and `recab update` keeps it (`update.rs:368-369`). The earlier `tools/recab/src/update.rs` row is removed. Overrides are environment variables, which the 1.0 recab passes on (`update.rs:184-186`), and recupdate's warning lines pass through it (`update.rs:159-160`). The Updater and Recab app windows reach new installs only; the desktop notification from the base's recupdate covers installed systems (section 7, "Installed 1.0 systems").
- **Brief fact: no unit tests.** Verification is host scenarios, a VM scenario, CLI dry runs and fail-before steps inside the scenarios; no unit tests are planned.
