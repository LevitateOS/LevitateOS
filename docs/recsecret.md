# recsecret: our own password store

Status: **implemented in code and verified on LevitateOS 1.3 (`infra` VM) for Steps 1–4, 5A, and 6A; Steps 5B and 6B wired in code (unbuilt/untested on AcornOS/OpenRC/musl); Step 7 (`recmcp`) deferred.** The owner: "I think we should just make our own." Section 12 has the owner's choices; section 13 is the order of work; section 14 records the deliberate adjustments made during implementation.

## 1. In short

1. Programs keep passwords and sign-ins in one shared place, the **Secret Service** (`org.freedesktop.secrets`): Firefox and Chromium browsers, git, mail programs, Wi-Fi settings,
   chat programs. recsecret is that place, in one small program of ours.
2. **The person notices nothing.** Logging in opens it. No wallet to set up, no second password.
3. It replaces GNOME Keyring on AcornOS. **AcornOS only** (the owner, 2026-12-30): LevitateOS and BLOODLOSS keep passwords in KDE Wallet.
4. No GTK, no GNOME, no KDE inside. The one window it has is a small Qt program that starts only when a password is really needed.
5. Its states are an explicit table (section 6). An agent can read them and repair what is wrong.

## 2. What there is today

| | AcornOS | LevitateOS |
| --- | --- | --- |
| The store | GNOME Keyring 51.1 (2.7 MB) | KDE Wallet (`ksecretd`) |
| Its password window | `gcr` (1.1 MB), GTK 3 | KDE's |
| Opened at login by | `pam_gnome_keyring.so` in Alpine's `base-auth` and `base-session` | `pam_kwallet5.so` in reclogin's PAM file |
| Started on demand by | its own D-Bus file | a D-Bus file and unit of ours (`recipes/plasma.rhai`), because KDE ships none |
| After an automatic login | locked; asks at first use | locked; asks at first use |
| In a guest session | an empty store without a password | switched off |

The gain is not size: about 4 MB, and GTK 3 stays for Firefox. The gain is one behaviour, one place to repair, no foreign desktop's parts, and states an agent can read.

Fedora 45 plans to replace GNOME Keyring and KDE Wallet by `oo7`, also in Rust. LevitateOS takes Fedora 45 packages, so a relock may bring `oo7-daemon` in: it must stay out, or two programs
want the same name.

## 3. The parts

| Part | Where | What |
| --- | --- | --- |
| `recsecret` | `tools/recsecret`, Rust, its own public repository like the other tools | the service, and the command for people and agents |
| `pam_recsecret.so` | the same repository | hands the login password over at login and at a password change. Nothing else |
| `recsecret-ask` | `tools/gui/secret`, Qt 6, with the shared frame of our apps | the window that asks for a password |
| recipe | `recipes/recsecret.rhai` | a system recipe for both C libraries |

It runs as the person, never as root, one for each account. It has no network. It needs a D-Bus session bus, and works with systemd and with OpenRC.

## 4. What programs see

The complete Secret Service interface, version 0.2 of the freedesktop draft. Every method below has to work, because each is used by some program:

- **Service:** `OpenSession`, `CreateCollection`, `SearchItems`, `Unlock`, `Lock`, `GetSecrets`, `ReadAlias`, `SetAlias`; property `Collections`; the three collection signals.
- **Collection:** `Delete`, `SearchItems`, `CreateItem` (with `replace`); `Items`, `Label`, `Locked`, `Created`, `Modified`; the three item signals.
- **Item:** `Delete`, `GetSecret`, `SetSecret`; `Locked`, `Attributes`, `Label`, `Type`, `Created`, `Modified`.
- **Session:** `Close`. **Prompt:** `Prompt`, `Dismiss`, the signal `Completed`.
- Session algorithms `plain` and `dh-ietf1024-sha256-aes128-cbc-pkcs7`. The second is weak by today's standards and only hides the secret on the bus of the same account; libsecret asks for it first.
- Aliases `default` and `login` both name the one ordinary collection. The collection `session` lives in memory only. Programs may create more; those are opened with the same password.
- A session ends when its program leaves the bus. Object paths stay the same for the life of an item.

Checked against real clients, not only against the text: `secret-tool`, Firefox, a Chromium browser, `git-credential-libsecret`, NetworkManager's applet, Qt programs through QtKeychain, and on LevitateOS KDE programs.

**KDE programs** call KWallet's own interface. KDE's `kwalletd6` can pass that on to any Secret Service. To check first on LevitateOS, because step 6 rests on it: with `ksecretd` off, does a KDE program read and
write through recsecret? If not, LevitateOS keeps `ksecretd` until that is solved.

## 5. The file

- One file for each account: `~/.local/share/recsecret/store`, folder `0700`, file `0600`. `/home` is shared by both roots, so the store is the same in both.
- **A random key of 256 bits encrypts everything**, labels and attributes too, with XChaCha20-Poly1305. Only the version, the salt and the locks (below) are readable.
- **A lock is that key, encrypted once more.** There are two kinds: `password` (the login password through Argon2id, 64 MiB, 3 passes, a salt of its own) and `account` (after an automatic login, choice 2). A new
  password writes a new lock and never touches the secrets.
- The version, the counter and the locks are bound into the encryption as associated data, so nobody can swap parts of two files.
- Writing: a lock on the folder, a new file beside it, `fsync`, rename, `fsync` of the folder. The file before it stays as `store.old`. A full disk or a power cut leaves the old one whole.
- Limits: a secret 1 MiB, the store 64 MiB, 10,000 items. Above that the call is refused with the reason.
- **Going back to the older root must work.** So the format changes only in ways the version before can read. A program that meets a newer version says so and never writes to the file.
- No cryptography of our own: the RustCrypto crates (`chacha20poly1305` and `zeroize` are in the workspace already, `argon2` is new).

## 6. The states

Two words, computed each time and never saved. `docs/states.md` in the repository has the full table in the form of recab's: one sentence for a person, one for an agent, what may follow. A state without a row does not compile.

**The store**

| | State | When | A program that asks gets | What ends it |
| --- | --- | --- | --- | --- |
| K0 | none yet | no file | an empty store; the first secret makes the file | the first secret |
| K1 | open | the key is in memory | its answer | the last session of the account ends, or `lock` |
| K2 | locked | there is a file, nobody gave the password | a window, or an error where there is no screen | the right password |
| K3 | other password | the login password is right for the login, but opens no lock (root changed it, or the file came from another computer) | a window that asks for the **old** password once; then the lock is renewed | the old password, or `start-new` |
| K4 | damaged | the file does not decrypt or parse, `store.old` does | its answer, from `store.old`; the broken file is kept beside it | by itself, at once |
| K5 | lost | neither file can be read | an empty store; both files are kept, never deleted | `import FILE`, or nothing |
| K6 | newer | written by a newer recsecret | an error that says so | starting the newer root |
| K7 | cannot save | full or read-only disk | reading works; saving is refused with the reason | space |

**The question**

| | State | What follows |
| --- | --- | --- |
| Q0 | none | |
| Q1 | asking | one window for all programs that wait; they get the same answer |
| Q2 | wrong password | the window stays and says so; Argon2 makes guessing slow, there is no lock-out |
| Q3 | cancelled | the waiting programs get "cancelled"; the next question comes only after a new request, and at most once a minute for one program |
| Q4 | nobody can answer | no screen (SSH, a service): refused at once, never waiting |

K4 has to be said once: the last change may be gone.

## 7. Logging in and out

1. **auth:** `pam_recsecret` keeps the password in PAM's own memory, after the password was found right.
2. **session:** it becomes the person, starts `recsecret serve` if none runs, and gives it the password over a pipe. It never waits longer than 2 seconds and never refuses a login: `optional`, with `-` before it.
   The slow part (Argon2) happens in the service while the desktop starts; a program that asks meanwhile waits for it.
3. **password change:** the old and the new password renew the lock. If the service does not run, the module starts it for this.
4. **Automatic login, fingerprint, SSH key:** there is no password. See choice 2.
5. **The last session ends:** the service forgets the key and stops. Locking the screen does not close the store: programs go on working behind it.
6. **Guest session:** a store in memory only. Nothing asks, nothing is written.

PAM places: on AcornOS a line of ours in `base-auth`, `base-session` and `base-password` in place of GNOME's (`pam_stack` in `alpine-apk-package-effects.rhai` is where such lines are set, and its jump after a right password has
to reach ours); on LevitateOS in reclogin's file, `login` and `passwd`. `sudo`, `su` and polkit must not touch it.

## 8. The command

`recsecret` with `status`, `list`, `get`, `set`, `remove`, `unlock`, `lock`, `import`, `start-new`. All have `--json`. `get` writes the secret only when a program reads it or `--show` is given. `set` and `unlock` read from standard input or ask
without showing; a secret is never an argument, because every account can read those. An unlocked store answers over SSH too.

There is no app to manage passwords. Programs do that themselves, and an agent can do the rest.

## 9. Moving over what people have

At the first login with a password, while no recsecret store exists:
- AcornOS: `~/.local/share/keyrings/login.keyring` (GNOME's format, opened with the login password).
- LevitateOS: `~/.local/share/kwalletd/kdewallet.kwl` (KDE's format, the same).

The old files are read once, by code of ours that only reads, and are never changed or deleted. So the older root goes on working with them. What was not readable is named in `status`. The reader treats the file as hostile: limits on every
length, no panic.

## 10. Safety

- **What it protects against:** a stolen disk or a copied home folder without the login password; another account; a program that crashes.
- **What it does not:** a program that runs as the same account can read everything in an open store. That is so in GNOME Keyring and KDE Wallet too, and an agent is such a program. The texts must not promise more.
- Keys and secrets are wiped after use, kept out of swap (`mlock`) and out of crash records (`PR_SET_DUMPABLE 0`, `MADV_DONTDUMP`). Nothing secret goes into a log, an error or a D-Bus name.
- Under systemd the unit has the usual walls (no network, no new rights, only its folder writable). Under OpenRC the service sets the same for itself, as `recfirewall hold` does.
- `recsecret-ask` gets the names of the program and the store, never a secret, and gives the password back over a pipe. The program's name comes from its process and not from what it says, and is shown as plain text.
- The unlock pipe and the control socket (`$XDG_RUNTIME_DIR/recsecret/control`, `0600`) check the account of the other side.

## 11. What goes away

- AcornOS: `gnome-keyring`, `gnome-keyring-pam`, `gnome-keyring-openrc`, `gnome-keyring-lang`, and `gcr` if nothing else needs it (`network-manager-applet` asks for "a Secret Service", which recsecret then is). The keyring part of the guest's
  defaults in `recipes/lxqt.rhai`.
- LevitateOS, in step 6: `pam-kwallet`, `kwalletmanager5`, the D-Bus file and unit of ours in `recipes/plasma.rhai`, and the wallet lines in reclogin's PAM files. `kwalletd6` stays for KDE programs.
- `libsecret` stays on both: it is the library programs use to reach the store.

## 12. To decide

1. **Where?** Decided by the owner, 2026-12-30: **AcornOS only.** The first LevitateOS 1.4 (serial 6) had it without that decision; serial 7 went back to KDE Wallet. What this document says about LevitateOS is history. A computer installed
   from that first 1.4 keeps the program alone, to read its passwords out.
2. **After an automatic login?** Suggested: **open without a question.** Whoever chose automatic login gave the whole account away already; a password window later only annoys. The key then lies in a file only that account can read, and disk
   encryption protects it. Today it asks.
3. **What does an agent get through recmcp?** Suggested: **everything but the passwords themselves:** the state, names, removing, repairing and importing, without a question. What an agent reads goes to its AI provider. It can still use
   a password, for example `recsecret get NAME | program`, without reading it.

## 13. Order of work

Each step ends committed, and is useful alone. No image, kernel or package build in any of them.

1. The file and the states: `store`, `docs/states.md`, the command without the service.
2. The Secret Service, tried on a private bus (`dbus-run-session`) with `secret-tool` and git.
3. `pam_recsecret` and the login, with systemd and OpenRC. On musl a PAM module needs a shared library: `-C target-feature=-crt-static` for that part.
4. `recsecret-ask`.
5. AcornOS: the recipe, the PAM lines, moving over, the guest, taking GNOME Keyring out.
6. LevitateOS: dropped, see section 12.
7. recmcp's tool, after its log tools are in.

**Tests**, on the LevitateOS 1.3 machine on `infra` (`.artifacts/infra-vm/README.md`), never on the development computer. AcornOS has no machine yet, so there everything stays untested until its next image, and the report says so.
- Save, read, replace, remove with each program of section 4; ten programs at once; one that leaves in the middle.
- Log in, out and in again; a wrong password; a password change by the person, and by root (K3); automatic login; guest; SSH without a screen (Q4).
- Cut the power while it writes; a full disk; a damaged file; both files damaged; a file from a newer version; the other root.
- Move over a real GNOME and a real KDE store, and broken copies of both.
- Look for the secret afterwards in the log, the crash records, the swap and the process list: it must not be there.

## 14. Adjustments made during implementation

- **Locked `SearchItems` placeholder:** because item attributes are encrypted on disk, a locked `SearchItems` call cannot know which items match. It returns a placeholder object path so `Unlock()` can trigger the password prompt for clients such as `secret-tool` and `git-credential-libsecret` (see `tools/recsecret/docs/states.md`).
- **KDE Wallet bridge (`etc/xdg/kwalletrc`):** verified live on LevitateOS 1.3 that `kwalletd6` reads and writes through `recsecret` with zero `.kwl` files created when `etc/xdg/kwalletrc` sets `[Wallet] Enabled=true`, `First Use=false`, `Default Wallet=Login`, `[KSecretD] Enabled=false`, and `[org.freedesktop.secrets] apiEnabled=true`.
- **`MemoryDenyWriteExecute=yes`:** verified live on LevitateOS 1.3 that Qt 6 Wayland `recsecret-ask` runs cleanly under `MemoryDenyWriteExecute=yes` and the rest of `recsecret.service`'s unit hardening, so it stays enabled.
- **`pam_recsecret.so` linking and service guards:** explicitly links `libpam.so.0` (`DT_NEEDED`) so `RTLD_LOCAL` callers resolve PAM symbols; isolates caller `DBUS_SESSION_BUS_ADDRESS`/`XDG_*` variables; guards excluded services (`sudo`, `sudo-i`, `su`, `su-l`, `polkit-1`, `doas`, `xscreensaver`, `kde*`) and uid 0; recognizes `reclogin-autologin` automatically so AcornOS's `base-session` include avoids double session tracking.
- **`oo7-daemon` exclusion:** not added to `distro/variants/levitate/distro.toml` yet because `xtask base lock` rejects excluded package names absent from the current Fedora 45 index; noted there as a reminder for future relocks.
- **KDE Wallet `.kwl` magic header and SHA-1 quirk:** real KDE 6 `.kwl` files start with `KWALLET\n\r\0\r\n` (12 bytes), version `0.1`, cipher `3` (Blowfish-CBC; `2` = GPG), hash `2` (PBKDF2-SHA512 using sibling `.salt`; `0` = legacy SHA-1), followed by the MD5 folder/entry hash table. KDE's `sha1.cc` defines `Q_BYTE_ORDER Q_BIG_ENDIAN` unconditionally, so `kwallet_sha1` matches its little-endian word load/store on x86_64 while keeping the bit length big-endian.
- **`recsecret-ask` focus handling:** keeps the password `QLineEdit` read-only (not disabled) while awaiting verification and sets `autoDefault=false` on Cancel, preventing Return from shifting focus to Cancel and dismissing the dialog on wrong passwords (`Q2`).
