# Release public keys

The public halves of the release signing keys. Every image carries the `*.pub`
files and `revoked.json` (+ `.sig`) at `/usr/share/levitate/release-keys/`,
where `recupdate` checks signatures against them. An image built without a key
refuses every release. Private keys never come here; how they are made and kept
is in [`docs/release-keys.md`](../../../docs/release-keys.md).

File names give the role:

- `<name>.pub`: a release key. Signs `release.json`, `stable.json` and
  `bridge.json`. Made by `levitate-release-key keygen --name <name> --role release --out <name>.age`.
- `<name>.root.pub`: a root key. Signs `revoked.json`, the list of
  withdrawn release keys, and a release only to recover from a lost or
  withdrawn release key (offline). Made by `levitate-release-key keygen --name <name> --role root --out <name>.root.age`.
- `revoked.json` + `revoked.json.sig`: the newest list of withdrawn keys,
  copied here by `cargo xtask release revoke --publish`. It is the floor every
  new base starts from; a system never trusts a key in it, whatever it fetches.
  The build refuses a list that no `*.root.pub` here verifies, because
  recupdate would then refuse every command; `LEVITATE_OMIT_REVOCATION_FLOOR=1`
  builds the image without it.

Today this folder holds `2026-11.pub` alone: no root key and no list. 1.1 is
built and signed that way.

Each `.pub` file is the 32-byte Ed25519 public key in base64 and a newline.

A key leaves service in one of two ways:

- Retire: delete its `.pub` here. Releases built after that no longer trust
  it; releases it signed earlier stay valid on the systems that run them.
- Revoke: `cargo xtask release revoke --add <name>`, signed with a root key.
  Every system that sees the list refuses it at once, for old releases too.

## 1.0 bridge

Systems on 1.0 read only one-line `.sig` files and trust only `2026-11`. Until
the cut-off below is set, `release publish` and `release refresh` keep each
`.sig` one line long. After it, the channel may be signed by newer keys only,
and 1.0 systems update through the bridge named per OS below
(`cargo xtask release status` prints the commands).

Cut-off: not set

Bridge levitateos: not set
Bridge acornos: not set
Bridge emberos: not set (no EmberOS 1.0 published yet)
