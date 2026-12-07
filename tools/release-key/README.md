# levitate-release-key

The offline signer of LevitateOS and AcornOS releases. It is the only program that ever holds a release signing key in memory.

- A key file is an Ed25519 seed encrypted with the `age` passphrase format (scrypt), so `age -d` can restore it on any machine.
- The passphrase is read from `/dev/tty` only, never from an argument or the environment.
- The seed lives in memory only and is zeroized after use. The process is made non-dumpable at start.
- There is no network code.

`cargo xtask` never reads a private key. It writes the bytes to sign into files and runs `levitate-release-key sign KEY FILE...`, which writes `FILE.sig` for each file and prints its SHA-256.

Run `levitate-release-key` without arguments for the full usage. The design is in the LevitateOS repository: `docs/production-readiness-designs/02-release-key-and-channel-trust.md` and `docs/release-keys.md`.

Licensed under MIT or Apache-2.0, at your option.
