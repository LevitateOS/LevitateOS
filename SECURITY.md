# Security policy

## Supported versions

The latest release of each operating system, LevitateOS, AcornOS and EmberOS, is supported. Releases are listed at https://github.com/LevitateOS/releases/releases and described at https://levitateos.org. LevitateOS 1.2 and AcornOS 1.2 are previews; EmberOS 1.2 is the first production release, tested in virtual machines only, with no records from real servers and no root key. Releases marked preview receive fixes only by moving to the latest release. EmberOS 1.2 declares a support end of 2027-07-01 and updating from 1.1 is tested; the published EmberOS 1.0 installer could not finish the default server set, so a 1.0 system may need a reinstall from 1.2. Older releases get a fix only by moving to the latest one. The support period of a release line, the release cadence and the target time to fix a problem are in [`docs/support-policy.md`](docs/support-policy.md).

## Reporting a vulnerability

Report it privately, in one of two ways:

- GitHub's private vulnerability reporting for this repository: open the **Security** tab of https://github.com/LevitateOS/LevitateOS and choose **Report a vulnerability** (https://github.com/LevitateOS/LevitateOS/security/advisories/new). This needs a GitHub account. If the tab has no **Report a vulnerability** button, use the e-mail address below.
- E-mail to security@levitateos.org. No account is needed.

Please do not open a public issue for a security problem. The same contacts are listed at https://levitateos.org/.well-known/security.txt.

Include:

- which release (version, and the ISO or installed system) or which commit is affected;
- what you did, what you expected and what happened;
- the smallest steps or files that reproduce it;
- what an attacker gains from it, if you know.

## What to expect

This is a small project. We read every report and answer it, usually within a few days, and we tell you whether we accept it as a vulnerability. We fix the serious ones first and publish the fix as a new release. The target times are in [`docs/support-policy.md`](docs/support-policy.md): within 7 days of the upstream fix for an urgent one, otherwise in the next monthly release. We credit you in the release notes if you wish.

Problems in software we package but do not write (the Linux kernel, Fedora, Alpine or Rocky Linux packages, Ginux) are fixed upstream. We pick the fix up in the next release, and we may forward your report.

## Signing keys

Releases are signed with Ed25519 keys. Their public halves are committed in `distro/keys/release/` and every image carries them under `/usr/share/levitate/release-keys/`. `recupdate`, `recab update` and the installer accept a release only when its `release.json` (and the channel file `stable.json`) has a valid signature from a key in that folder that is not withdrawn. The private keys are never in CI or in a repository. Today there is one key, the release key `2026-11`, and it is a plain file on the owner's machine; releases 1.1 and 1.2 are signed with it and carry no other key. The planned step to encrypt it with a passphrase and sign only through a separate signer program has not happened as of 1.2, and every later key must be made encrypted from the start. How the keys are made, kept, used and replaced is in [`docs/release-keys.md`](docs/release-keys.md).

There are two kinds of key:

- A **release key** (`<name>.pub`, for example `2026-11.pub`) signs releases and channel files.
- A **root key** (`<name>.root.pub`) signs the list of withdrawn keys, `channels/revoked.json` in LevitateOS/releases. It is kept offline and signs a release only to recover when the release key is lost or withdrawn. A list never withdraws a root key. There is no root key yet: the first one comes in a release after 1.1, and until then no list of withdrawn keys is published and a key can only be retired. <!-- true while distro/keys/release holds no *.root.pub; change when one is added -->

A key leaves service in one of two ways:

- **Retired**: a newer release no longer carries it. Systems on the newer release stop trusting it; older releases stay valid.
- **Revoked**: its name and public key go into `revoked.json`, signed by a root key. Systems refuse every signature by it from then on, including the channel and old releases, and say why.

What revocation does: once a system has seen the list (it fetches it on every check and remembers it, and every base built after a list is published carries the newest one as a floor), a stolen release key cannot get a release or a channel accepted on that system. On a system whose base carries a root key, `recupdate apply` and `recupdate fetch` refuse to go on when the list cannot be checked.

What revocation cannot do:

- It cannot help a system that never fetches the list, for example one kept offline.
- Systems still on 1.0 have no revocation check at all. They trust exactly the keys their base carries (`2026-11`) until they update. While a 1.0 bridge exists (see `docs/release-keys.md`), a thief of `2026-11` could sign a release those systems accept. The bridge ends on the cut-off date written in `distro/keys/release/README.md`.
- Systems on 1.1 and 1.2 carry no root key, so no list can apply to them either. They trust the keys their base carries (`2026-11`) until they update to a release that carries a root key. <!-- true while distro/keys/release holds no *.root.pub; change when one is added -->
- It cannot withdraw a root key. A lost root key is replaced through a release.

If a release key is stolen: the owner re-signs every release on offer with another key (`cargo xtask release resign`), publishes a list that withdraws the stolen key (`cargo xtask release revoke`), signs a new channel, and announces it here and in the release notes. The step-by-step runbook is in `docs/release-keys.md`.

Every channel file from the 1.1 channel on carries `issued` and `expires` dates (45 days apart) and is re-signed before it expires. The 1.0 channel file has neither date, and 1.0 systems check only the signature and the serial. A system that sees an expired channel, one older than a channel it saw before, or one dated after its own clock says so, because someone may be hiding newer releases from it. The current release and how to check it by hand are at https://levitateos.org/security/channel.
