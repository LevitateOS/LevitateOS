# Security policy

This repository holds the release files of LevitateOS and AcornOS: the ISOs, the signed `release.json` manifests, the package parts and `channels/<os>/stable.json`. The project's source and its security reports are in https://github.com/LevitateOS/LevitateOS.

## Supported versions

The latest release of each operating system is supported. The first releases (1.0) are previews.

## Reporting a vulnerability

Report it privately, in one of two ways:

- GitHub's private vulnerability reporting for LevitateOS/LevitateOS: open the **Security** tab of https://github.com/LevitateOS/LevitateOS and choose **Report a vulnerability** (https://github.com/LevitateOS/LevitateOS/security/advisories/new). This needs a GitHub account. If the tab has no **Report a vulnerability** button, use the e-mail address below.
- E-mail to security@levitateos.org. No account is needed.

Please do not open a public issue for a security problem, and do not report one here.

Include the release (version and file), what you did, what you expected, what happened, and the smallest steps that reproduce it. If you found a file here that does not match its published hash or signature, say which file and what you compared.

We read every report and answer it, usually within a few days. We make no promise about how long a fix takes; a fix ships as a new release.

## Signing keys

Each release's `release.json` is signed (`release.json.sig`, Ed25519), and so is each channel file `channels/<os>/stable.json`. The public keys are in `distro/keys/release/` in LevitateOS/LevitateOS and every image carries them under `/usr/share/levitate/release-keys/`. Check a signature, and the SHA-256 and size of every file inside the manifest, before you trust a file from this repository. The ISO's SHA-512 is on https://levitateos.org/download/ and in the release notes.

A `.sig` file may hold more than one line. Each line is one base64 Ed25519 signature over the exact bytes of the signed file, and the file is good when one line verifies with a key you trust that is not withdrawn. To check by hand, take the key's base64 from its `.pub` file and verify each line with any Ed25519 tool.

- `<name>.pub` is a release key: it signs releases and channel files.
- `<name>.root.pub` is a root key: it signs `channels/revoked.json`, and a release only when the owner recovers from a lost or withdrawn release key.

`channels/revoked.json` (+ `.sig`) lists withdrawn release keys: `{"kind": "revoked", "schema": 1, "serial": N, "date": "YYYY-MM-DDTHH:MM:SSZ", "revoked": [{"name", "key", "reason"}]}`, signed by a root key. A signature by a key in that list does not count, whatever its date. Installed systems whose base carries a root key fetch this file on every check and remember the newest one they verified. No root key exists yet, so this file is not published yet: releases up to 1.1 trust only the release key `2026-11`, and a key can only be retired, not withdrawn, until a release carries a root key. <!-- true while distro/keys/release holds no *.root.pub; change when one is added -->

From the 1.1 channel on, `stable.json` carries `"channel": {"name": "stable", "issued": "<RFC 3339>", "expires": "<RFC 3339>"}`, 45 days apart (the 1.0 channel file has neither date). The owner re-signs it before it expires. A channel past its `expires` date is stale: someone may be serving an old copy. The current release and how to check it are at https://levitateos.org/security/channel.

A release may also carry `bridge.json` + `bridge.json.sig`: a byte copy of its `release.json` signed by an old key alone, for systems on 1.0 that trust only that key. See `docs/release-keys.md` in LevitateOS/LevitateOS.

Key changes, withdrawals and what to do after a key is stolen are announced in the release notes and in the main repository's SECURITY.md.
