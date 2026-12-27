# Languages, input methods and accessibility across installer, login screen and apps

Findings covered: LEV-13 (medium), X-03 (medium), X-04 (medium), X-05 (medium), REC-25 (medium), OS-36 (low), RDS-16 (low)

This is a design only. Nothing was built, booted or run. Code was read at the superproject checkout of 2026-12-07: reclogin `89b622d`, tui `735d251`, gui `f525d5d`, plus recstrap, the builder and the variants in the same checkout.

## Problem

### LEV-13: few locales on LevitateOS

- The base lists `glibc-minimal-langpack` and 13 `glibc-langpack-*` packages: cs de en es fi fr it nb nl pt ru sr sv (`distro/variants/levitate/distro.toml:143-169`).
- recsetup offers only locales that have a compiled directory with `LC_CTYPE` under `/usr/lib/locale` (`tools/recstrap/src/bin/recsetup/target.rs:345-366`). It refuses any other name, with no override (`plan.rs:293-304`).
- One correction to the audit: each langpack covers every region of its language (en_GB, de_AT, pt_BR and so on). So LevitateOS has 13 *languages*, not 13 `LANG` values. The conclusion still holds. Polish, Japanese, Chinese, Korean, Turkish, Danish, Greek, Ukrainian, Hungarian, Romanian, Arabic, Hebrew and many more have no locale.
- This was a decision, not an oversight: "Languages: the 13 glibc language packs" (`docs/desktop-todo.md:397`, decision 8 at `:500`).
- A trap for any fix: `glibc-all-langpacks` ships one `locale-archive` file, not directories. Today's `locales()` would list none of its locales.
- AcornOS: musl offers `C.UTF-8` plus the names in `usr/share/i18n/locales/musl` (`target.rs:350-356`). musl's `LC_CTYPE` is UTF-8 for any name, so the list is narrower than what musl can actually do.

### X-04: no translation support anywhere we wrote

- **Install TUI** (tools/tui, TypeScript on Bun): every string is an English literal. Locale names are shown through `Intl.DisplayNames(["en"], ...)` (`tools/tui/apps/install/system-setup/src/domain/locale.ts:44-47`). The guide's pages come from `@levitate/docs-content` (`docs/content`), the same English content as the website (`tools/tui/apps/live-tools/install-docs/src/docs.ts:1,32`).
- **reclogin**: English literals in the screens (`tools/reclogin/src/bin/reclogin-greeter/screens/other.rs:32-34,143,153`, `prompt.rs:44-76`, `second.rs:26`). Text is shaped with `FontSystem::new_with_locale_and_db("en-US", db)` and only the brand's fonts (`paint/text.rs:106-146`). Those are Newsreader and Instrument Sans, Latin only (`tools/reclogin/docs/how-it-works.md`). A CJK or Arabic full name, or any translated text, would show as empty boxes. This is also a decision: "Language: no picker. The screen uses the system's language" (`docs/reclogin.md:96`). The screen does not do that today: it reads `/etc/locale.conf` only for the 12/24-hour clock (`src/bin/reclogind/host.rs:22-45`).
- **Qt apps** (tools/gui: Recipe, Recab, Recdirstat, Updater): the strings are already marked. There are about 1,190 `tr(` calls. But there is no `.ts` file, no `QTranslator` and no `qt_add_translations` (`recipe/src/main.cpp:14-22`; `docs/gui-ux-gaps.md:219`, X24). Plurals are built in English: `counted(count, one, many)` (`kit/words.h`).
- **CLIs** (recsetup, recab, recupdate, recpart, recstrap, recipe): English. Their JSON carries machine classes (for example recab's `ErrorClass`, `tools/recab/src/error.rs:21`, in the contract `contract.rs:15-22`). That is the hook a front end can translate from.
- **Hand-over prompts** ("Copy for agent", `kit/parts.h` `copyForAgentButton`) are English facts for the person's own agent.

### X-03: the login screen cannot be used without sight

- reclogin draws straight to KMS with no toolkit, so AT-SPI and Orca cannot see it (`tools/reclogin/docs/how-it-works.md`).
- Screen readers are out of the first version by decision (`docs/reclogin.md:109`, `docs/reclogin-technical.md:149`, `docs/reclogin-plan.md:66`). What exists is the on-screen keyboard, the Caps Lock warning and contrast.
- The greeter runs with no rights, an empty environment and Landlock that allows only read access to the brand folder, xkb, zoneinfo, libinput data and the libraries (`README.md:933`). It cannot open a sound device.
- Orca does ship in the default set on both OSes (`recipes/screen-reader.rhai:40-41`, `distro/variants/levitate/distro.toml:211`, `acorn/distro.toml:183`). So a blind user has a screen reader after login, but has no way to log in. The open item "High-contrast and large-text settings reachable from the login screen" is still unticked (`docs/desktop-todo.md:433-434`).

### OS-36: the installer is visual only

- The live medium is the base system. On `tty1` and `ttyS0`, getty starts `install-ux`. That runs `install-split`, a vt100 emulator drawing two panes: a root shell and the guide (`distro/contract/src/install_ux.rs:1-17,38-45`). `install-split` is its own Rust program, `distro/builder/install-split-pane`. It has a key bar at the bottom. Its host keys are all Ctrl-<char> on purpose, so it never takes a key the panes need (`src/main.rs:54-58`). Even with a console screen reader, a split full-screen layout would be read as noise.
- The kernel is built from `x86_64_defconfig` plus `distro/variants/_shared/kconfig`. Neither sets `CONFIG_ACCESSIBILITY` or `CONFIG_SPEAKUP*`, so speakup is not built. `CONFIG_SPEAKUP` sits inside `if ACCESSIBILITY` (`drivers/accessibility/Kconfig:2,19,34` in both 6.18.63 and 7.3.4). `linux-compile.rhai:58-62` stops the build when olddefconfig drops a value, so a speakup line without `CONFIG_ACCESSIBILITY=y` would fail both kernel builds.
- The USB serial drivers braille displays use are already on (`distro/variants/_shared/kconfig:382-388`: `USB_SERIAL`, `FTDI_SIO`, `PL2303`, `CP210X`, `CH341`).
- The base locks have no `alsa-lib`, `espeak-ng`, `espeakup` or `brltty` (`distro/builder/os-recipes/sources/levitate-rpm-lock.rhai`, `acorn-apk-lock.rhai`). `alsa-lib` and `espeak-ng` appear only in the desktop locks.
- Both desktop locks also carry `pipewire-alsa` and `pcaudiolib` (`levitate-rpm-desktop-lock.rhai:558,564`, `acorn-apk-desktop-lock.rhai:517,523`). `pipewire-alsa` turns ALSA's `default` device into PipeWire. `espeak-ng` plays through `pcaudiolib`, which tries PulseAudio and then ALSA `default`. Before login no PipeWire runs, so plain `espeak-ng` is silent at the login screen of a desktop install. `alsa-utils` (`aplay`) is in the AcornOS desktop lock only (`acorn-apk-desktop-lock.rhai:34`).
- The boot menu has three entries: Live, Emergency and Debug (`distro/builder/src/release.rs:21-55`). `loader.conf` is `default …`, `timeout 5`, `console-mode max` (`tools/reciso/src/lib.rs:292`). None of these is accessible.
- Alpine v3.24 has `brltty` and `espeak-ng`, but no `espeakup` package. I checked the community and main APKINDEX the audit fetched.

### X-05: no input method

- Neither lock has `fcitx5` or full `ibus`. Only `ibus-libs` is present, as a library dependency (`levitate-rpm-desktop-lock.rhai`). This is decided: "Input methods: none (decision 8)" (`docs/desktop-todo.md:400`, `docs/daily-driver-audit.md:218`).
- CJK fonts do ship (`recipes/fonts-cjk.rhai:39-42`).
- Alpine v3.24 has `fcitx5`, `fcitx5-qt`, `fcitx5-gtk`, `fcitx5-configtool`, `fcitx5-chinese-addons`, `fcitx5-anthy`, `fcitx5-hangul`, `fcitx5-rime` and `fcitx5-chewing`. It has no `fcitx5-mozc`. Fedora 45 has all of these, mozc included.
- A conflict to design around: on Plasma Wayland, KWin runs one input method at a time. LevitateOS already uses that slot for `plasma-keyboard`, the on-screen keyboard (`docs/desktop-todo.md:432`).

### REC-25 and RDS-16: the Qt apps are hard to use with a screen reader

- `ClickLabel` is a `QLabel` with click and key handlers (`tools/gui/kit/parts.cpp:128-195`). It is exposed as static text, so Orca does not announce it as something to press. It is used in about 32 places.
- `Tile`, `StepMark` and the `Card` tone are painted, with no text for assistive tech (`kit/parts.h:31-39,73-101`).
- Every Install button reads only "Install" (`docs/gui-ux-gaps.md:319`, R60).
- There are only 10 `setAccessibleName` calls in all of `gui/`.
- `DiskMap` takes no focus and reacts only to the mouse (`disk/src/map.h:16-64`, `map.cpp:227-234`). Its kinds are told apart by colour alone (`gui-ux-gaps.md:540`, D62).
- Recdirstat's browse page already has a list view (`QTreeWidget rows_`, `disk/src/browse.cpp:118-140`). It is the natural screen-reader path, but the map is the default.
- No translations load (see X-04).

## Constraints and prior decisions

- These owner decisions are reopened here, not silently overridden: desktop decision 8 (13 langpacks, no input methods) and reclogin decisions 12 (no language picker) and "no screen reader in the first version". Each change is listed under Owner decisions.
- No feature may call an AI model. Translations are files made by people. Nothing translates at run time. A catalog drafted with machine help before review is a development question, not a feature, and is an owner decision.
- Text that agents read gives facts and the way forward. CLI output and hand-over prompts are what agents read.
- AcornOS stays musl and small. Nothing glibc-only goes onto it. Every new piece here exists natively in Alpine, or is a small C program Recipe builds against musl.
- Recipe is the package manager. New desktop pieces are Recipe groups, like `screen-reader`.
- `/etc` is read-only on the booted root of A/B installs until topic `01-per-machine-state` lands. Until then, a 1.0 A/B system writes `/etc` changes into the other root and restarts into it (see Installed 1.0 systems).
- recab and the Recab app ship outside `base.tar.zst`. A base update does not change them (see Installed 1.0 systems and D9).
- No backwards compatibility layers. Old pieces are replaced, not kept alongside (`ClickLabel` goes away).
- CI stays quick checks. Product builds and VM scenarios run locally in libvirt session domains.
- The Linux VT console font holds at most 512 glyphs and cannot show CJK, Arabic or Hebrew. Anything drawn on the live console (install-split, install-docs, the helper apps) can only be translated into Latin, Greek and Cyrillic scripts.

## Options considered

**Locales (LEV-13)**
1. *Add another dozen langpacks.* Rejected. It moves the line without removing it, and every language left out is a new bug report.
2. *Install the chosen langpack at install time as a Recipe group.* Rejected. It needs a group per language, and installed 1.0 systems would need a separate install step per language.
3. *Compile the chosen locale with `localedef` at install time.* Rejected. recsetup deliberately "compiles no locales" (`target.rs:259`). Compiling needs `glibc-locale-source` and writes into a read-only root.
4. **Chosen:** `glibc-all-langpacks` in the base, and recsetup reads the archive's names. Measured on the EL10 host: `locale-archive` is 229,754,784 bytes raw, about 12 MB with xz and 18 MB with zstd -19, so the ISO cost is small. The package also ships `locale-archive.real`, a hard link to the same data. The builder deletes it (section 1), so each root carries about 230 MB, not 460 MB. The 20 GiB A/B root takes that easily.

**Translations (X-04)**
1. *One format for everything, Qt included (gettext PO, converted with `lconvert`).* Rejected for the Qt apps. `tr()` is already in about 1,190 places, and Qt Linguist handles Qt's contexts and plurals natively. Converting adds a step that can drift.
2. *Fluent (`.ftl`) for Rust and TS.* Rejected. It is a weaker fit for translators' tools than PO, and gives nothing over PO for the few hundred strings involved.
3. *Translate the CLIs too.* Rejected for now. CLI text is read by agents and pasted into reports. Mixed-language logs make help harder. Front ends translate from the machine classes the CLIs already emit.
4. **Chosen:** two catalog formats. Qt `.ts` for the Qt apps. Gettext PO for our Rust and TypeScript front ends (reclogin greeter, install TUI). Both are compiled into the binaries, with no runtime catalog files. Both use the same lookup rule.

**Login screen speech (X-03)**
1. *Put a toolkit under the greeter so Orca can read it.* Rejected. It throws away reclogin's design (no toolkit, no compositor) and its sandbox.
2. *Accessible fallback: log in on a text console with speakup, then start the session from there.* Rejected as the main path. It is hard to discover, and the session would not be registered the way reclogin registers it. It stays as the documented path on installs without a desktop, where there is no greeter.
3. **Chosen:** a self-voicing greeter. The greeter sends short "say" texts. A speech worker that reclogind starts in the `audio` group speaks them with `espeak-ng`.

**Console speech and braille (OS-36)**
1. *BRLTTY alone, for braille and speech, on both OSes.* Kept as the AcornOS fallback (see D5). Blind Linux users mostly expect speakup.
2. **Chosen:** kernel speakup (`speakup_soft`) with `espeakup` for speech, and `brltty` for braille, in a new `console-reader` group. It goes on the live medium the same way the `network` group does, and into the target when the person asks for it.

**Input methods (X-05)**
1. *IBus.* Rejected. Plasma and LXQt integrate better with fcitx5, and Alpine's IBus engine set is thinner.
2. **Chosen:** fcitx5 in a new `input-methods` Recipe group. It is installed and switched on when the chosen locale is Chinese, Japanese or Korean, and can be installed on request otherwise.

## Design

### 1. All glibc locales (LEV-13)

- `distro/variants/levitate/distro.toml`: replace `glibc-minimal-langpack` and the 13 `glibc-langpack-*` entries with `glibc-all-langpacks`. Update the comment.
- `fedora-rpm-package-effects.rhai` `package_effects`: delete `usr/lib/locale/locale-archive.real`. Only glibc's `build-locale-archive` reads it, from the package's scriptlet, and scriptlets never run in this builder (`fedora-rpm-package-effects.rhai:3-6`). Without it no copy step (composed tree, EROFS, `recab copy`) can split the hard link and double the size. The step then checks that `locale-archive` exists and is a regular file, and throws if not.
- recsetup `locales()` for glibc: list compiled directories as today, plus every name in `usr/lib/locale/locale-archive`. Read the archive's own name table (header magic `0xde020109`, then the name hash table). Check the layout against glibc's `locarchive.h` when implementing. This is a small read-only parser in `target.rs`. It does not run `localedef`, because recsetup inspects target files and does not execute target programs.
- Normalize names as today (`normalize_locale`, `target.rs:320-335`). Offer only UTF-8 names. Legacy charsets add no value to a new install.
- musl (AcornOS): keep the musl-locales list as "suggested". Also accept any well-formed `ll_CC.UTF-8`. Print this warning: "musl has no locale data for <name>: programs translate their own messages, dates and numbers use the C form." Today's refusal (`plan.rs:294-298`) stays only for glibc, where an unknown name really does not work. Its text is unchanged: it already names `recsetup inspect locales` as the way forward (`inspect_hint("locales")`, `plan.rs:297`).
- Release notes and the download page drop the "13 locales" limit (LEV-16 is the release-notes topic).

### 2. Catalogs and language lookup (X-04)

**What gets translated, and what stays English**

| Surface | Translated | Why |
|---|---|---|
| Qt apps (Recipe, Recab, Recdirstat, Updater) | yes | people read them |
| reclogin greeter | yes | people read it |
| Install TUI apps (`disk-plan`, `base-system`, `system-setup`) and install-docs chrome (keys, status bar) | yes, Latin, Greek and Cyrillic scripts only | VT font limit |
| Guide pages (`docs/content`) | no, deferred | shared with the website; a content project of its own (D3) |
| CLI output and JSON | no | agents and logs read it; front ends translate by class |
| recsetup plan lines shown inside a front end | no, English; the front end translates only the section name (`Section`) above them | same text as the CLI; see D4 |
| "Copy for agent" text | no, English, plus one line "The person reads: <language name>" | the agent gets one consistent language (D4) |

**Lookup rule (identical everywhere)**

1. Take the first set value of `LANGUAGE` (a colon list), `LC_ALL`, `LC_MESSAGES`, `LANG`.
2. Try `ll_CC`, then `ll`, then English.
3. A missing string falls back to English, never to an empty string.

The greeter has an empty environment, so reclogind passes the language in `State`. Its value is `LC_MESSAGES`, else `LANG`, from `/etc/locale.conf`. This follows step 1 of the rule, and is read the same way `time_locale()` reads `LC_TIME`, else `LANG`, for the clock (`tools/reclogin/src/bin/reclogind/host.rs:22-36`). A new `messages_locale()` sits beside it.

So a translated front end shows some English: plan lines, backend detail text and guide pages. That is intended (D4). The front end's own words, section names and class summaries are translated.

**Qt apps**

- `tools/gui/i18n/<app>_<ll>.ts` and `kit_<ll>.ts`, added with `qt_add_translations`. The `.qm` files are embedded in each app's resources.
- `main.cpp` of each app installs a `QTranslator` for `QLocale::system()`. It also loads Qt's own `qtbase_<ll>.qm` from `QLibraryInfo::path(QLibraryInfo::TranslationsPath)` when present. Fedora and Alpine ship those files with qt6-qttranslations or the equivalent package; check the lock and add it to the desktop seeds if it is missing.
- `counted(count, one, many)` (`kit/words.h:8`) is removed. Callers use `tr("%n program(s)", nullptr, n)`. Qt picks plural forms only from a loaded `.qm`, so English would otherwise read "1 program(s)". Each app therefore ships an English numerus-only catalog, `<app>_en.ts` and `kit_en.ts`, as Qt's documentation advises. It holds only the `%n` strings with their English one and many forms. `main.cpp` always loads it first, then the reader's language on top.
- `counted()` goes in the same change that adds the English catalogs, never before.
- `cargo xtask i18n check` fails when a `%n` source string has no English plural forms in `<app>_en.ts` or `kit_en.ts`.
- Backend messages: the app shows a translated summary picked by the backend's class (recab `ErrorClass`, recupdate and recipe classes), followed by the English detail text unchanged. When a class is unknown, the English text is shown alone.

**Rust (reclogin) and TypeScript (install TUI)**

- Source catalogs: `i18n/<domain>/<ll>.po` in each repo (`tools/reclogin/i18n/reclogin/`, `tools/tui/i18n/<app>/`). One template `.pot` per domain is generated from the code.
- reclogin: `build.rs` reads the `.po` files into a static table. A small `tr!("…")` / `trn!(one, many, n)` looks up the table, with no libintl and no new file paths under Landlock.
- TUI kit: `kit/core/src/i18n.ts` with `t()` and `tn()`. Catalogs are imported as JSON that a build step makes from the `.po` files, so `bun build --compile` embeds them.
- `Intl.DisplayNames(["en"], …)` in `locale.ts` becomes `Intl.DisplayNames([currentLanguage, "en"], …)`. Bun's ICU then names languages in the reader's own language.
- Extraction: `cargo xtask i18n extract` writes the `.pot` files (Qt: `lupdate`). `cargo xtask i18n check` fails when a template is out of date with the code, or when a `.po` file has a format or placeholder mismatch. That check is quick, so it runs in CI.

**Choosing the language on the live medium**

- `install-split` (`distro/builder/install-split-pane`) gets one more host key, a Ctrl-<char>, labelled "language" in its key bar beside "switch pane" and "quit". It is added to `HOST_KEYS` (`src/main.rs:56-59`). The key is picked the way Ctrl-] was: free in bash, less and the docs app. F2 is not used, because the panes need it.
- The key opens a list of the catalogs that the docs pane carries and that the console font can draw.
- Choosing one does four things:
  - It runs `setfont` with kbd's Latin, Greek and Cyrillic font (`LatGrkCyr-8x16` or the larger 12x22; check the exact file names in each OS's kbd package).
  - It restarts only the docs pane, with the new `LANG`.
  - It does not restart the root shell, so the shell's state in the middle of an install is kept. The key bar shows a notice instead (the pane-notice role, `src/main.rs:90`): "Shell: run export LANG=de_DE.UTF-8". The helper apps started from the shell after that are translated.
  - It records the choice so `system-setup` offers it as the default locale.
- The kernel command line may also preset it, as `rec.lang=de_DE.UTF-8`.

### 3. Fonts for any script on the login screen (X-03, X-04)

- The greeter loads the brand's fonts first, as today. It then loads fallback faces from a list file: `/usr/share/reclogin/fallback-fonts.list`, one absolute path per line.
- The `login-screen` recipe writes that file per OS: the Noto Sans CJK files from `fonts-cjk` (Fedora `google-noto-sans-cjk-fonts`, Alpine `font-noto-cjk`) and a Noto or DejaVu Sans that covers Greek, Cyrillic, Arabic and Hebrew from the `fonts` group.
- Landlock gets read access to exactly the paths in that list.
- A path that is missing is skipped and logged. With no fallback at all, the screen still works in Latin text.
- The locale given to `FontSystem` becomes the system's language, not the fixed `"en-US"`, so shaping picks the right CJK variant (for example Japanese or Chinese glyph forms).
- Right-to-left text is not designed here (see D3). The catalog list offers no RTL language until reclogin lays out RTL.

### 4. A self-voicing login screen (X-03)

**Pieces**

- `reclogin-speech` is a new small binary in `tools/reclogin`, not a mode of reclogind. So the root daemon does not link alsa-lib. reclogind starts it only when speech is on.
- It runs as the `reclogin` account with the `audio` group as its only supplementary group, with no-new-privileges. That group exists on Fedora and Alpine, and owns `/dev/snd/*` on both.
- It runs `espeak-ng --stdout` (from the `screen-reader` group, already in the default set) as its own child, one child per message. It reads the WAV from the child's stdout and writes the samples itself to ALSA through alsa-lib (in both desktop locks).

**Which sound device, and who owns it when**

- The worker never opens ALSA `default`. On a desktop install `pipewire-alsa` makes `default` mean PipeWire, and no PipeWire runs before login (see Problem). It opens `plughw:CARD=<id>,DEV=0` instead. `plughw` is defined by alsa-lib's own `alsa.conf`, and `pipewire-alsa` only overrides `default`, so this path bypasses PipeWire.
- The card is the first card with a playback PCM, or `speech-card = <id>` in `/etc/reclogin.conf` when that is set.
- `plughw` on HDA is exclusive. That is intended: one owner at a time. The owners are:
  - **Greeter on screen:** the speech worker.
  - **Session running and in front:** the session's PipeWire. reclogind stops the worker before it hands the console to a session, the same moment it pauses the greeter. The worker closes the device before it exits.
  - **Greeter shown again while a session runs in the background (switch user, lock):** WirePlumber releases ALSA devices when its seat session becomes inactive (logind on LevitateOS, elogind on AcornOS). Check that the locked WirePlumber builds do this on both OSes. If the device is still busy, the worker exits with "the sound device is in use by another session". The greeter shows that reason (see "When it fails").
  - **Text console (espeakup):** only on installs without a desktop, and on the live medium. Section 5 says why espeakup is never enabled on a desktop install, so it never competes with the worker or PipeWire.
- A scenario proves this on a desktop install with `pipewire-alsa` present (see Verification).

**Protocol**

- New `ToDaemon::Say { text: String, interrupt: bool }`. reclogind forwards it to the worker.
- New field `State.speech: bool`, so the greeter knows whether to send `Say`.
- The protocol `version` goes up by one. The greeter and reclogind ship together, so no compatibility layer is needed.

**What the greeter says**

- On focus change: the focused item's label and role ("Password, text field", "Shut down, button", "Vince, user, 2 of 3").
- On every message from PAM: its text.
- On login failure: the failure text.
- On a typed character in the password field: "star", never the character. On a typed character elsewhere: the character.
- The Caps Lock warning: when it appears.
- At start: the brand name, the clock, the focused item, and "Press Super, Alt and S to turn speech off".

**When speech is on**

- `speech = on` in `/etc/reclogin.conf`, a new key. recsetup's new accessibility action writes it (section 5).
- `rec.speech=1` on the kernel command line. The live and installed accessible boots pass it.
- Super+Alt+S pressed at the greeter. This is the same chord that toggles Orca in Plasma and GNOME. It toggles speech for this boot. reclogind starts or stops the worker.
- When it fails: if `espeak-ng` or the sound device is missing or busy, the worker exits. reclogind logs one line with the reason. The greeter shows "Speech is not available: <reason>" under the clock for ten seconds. The screen works as before.

**After login**

- recsetup's accessibility action also switches the screen reader on for sessions:
  - Plasma: `[ScreenReader] Enabled=true` in `/etc/xdg/kaccessrc`.
  - LXQt: an autostart entry for `orca`, and a global shortcut Super+Alt+S in the LXQt shortcuts defaults.
- Check whether Orca's own autostart entry honours its GSettings condition under LXQt. If it does not, write an unconditioned entry.

**Contrast and size**

- `large = on` in `reclogin.conf` scales all text and hit areas by 1.5.
- `contrast = high` swaps the brand palette for black, white and one accent.
- Both keys can also be toggled with Super+Alt+plus and Super+Alt+C, and are announced when speech is on.
- This closes `docs/desktop-todo.md:433-434`.

### 5. Console speech and braille on the live medium and installed systems (OS-36)

**Kernel**

- In `_shared/kconfig`: `CONFIG_ACCESSIBILITY=y`, `CONFIG_SPEAKUP=m`, `CONFIG_SPEAKUP_SYNTH_SOFT=m`. `CONFIG_ACCESSIBILITY` is the menu that encloses speakup; without it olddefconfig drops the speakup lines and `linux-compile.rhai:58-62` stops the build.
- The USB serial drivers braille displays use are already set (`_shared/kconfig:382-388`). No change.
- Both kernel lines must pass olddefconfig, so the prebuilt kernels need republishing (`cargo xtask kernel publish <distro>`).

**New group `recipes/console-reader.rhai`**

- glibc: `espeakup`, `brltty`, `espeak-ng`, `alsa-lib`, `alsa-utils`.
- musl: `brltty`, `espeak-ng`, `alsa-lib`, `alsa-utils`, and `espeakup` built by the recipe from a pinned, hashed source tarball against musl. It is a small C daemon that needs espeak-ng and alsa-lib, both native in Alpine.
- The group ships service files that are not enabled by default:
  - systemd: `espeakup.service`, `brltty.service` (Fedora's).
  - OpenRC: `espeakup` and `brltty` init scripts. The group writes the espeakup script if Alpine has none.

**Live medium**

- `distro/builder/src/default_set.rs` already builds the `network` group's tree into the live overlay (`:43`, `:350-388`). Generalize that one constant into a list, `LIVE_GROUPS = ["network", "console-reader"]`, and keep the same code path.
- The overlay enables nothing at boot except under the `rec.speech=1` or `rec.braille=1` tokens:
  - systemd: a generator, or `ConditionKernelCommandLine=rec.speech=1` on the units.
  - OpenRC: a check at the top of each init script, added to the default runlevel on the live overlay.
- brltty also starts by itself when a known USB braille display appears, through brltty's own udev rules, on both entries.

**Boot menu**

- New `BootRole::Accessible` in `distro/builder/src/release.rs`. Its menu suffix is " (Speech and braille)" and its tokens are `rec.speech=1 rec.braille=1`, in addition to the quiet set.
- Order: Live, Accessible, Emergency, Debug. One press of Down, then Enter, reaches it.
- Each role is its own UKI (`release.rs:21-22`), so this adds one more kernel and live initramfs to the ISO. Measure it at the first build and add it to the size notes with the `glibc-all-langpacks` growth. The existing `MAX_ISO_BYTES` check (2 GiB, `release.rs:19`) still guards the total.
- `loader.conf` gets `beep yes`. systemd-boot then beeps once per entry position on PCs with a speaker. Check that the systemd-boot shipped on both OSes supports `beep`.
- The download page and the ISO's README say: "For speech: press Down once, then Enter, at the boot menu."

**Install screen in the accessible boot**

- `install-ux` sees `rec.speech=1` or `rec.braille=1` and does not start `install-split`.
- It starts a plain root login shell and prints three lines: "Speech is on. Read the install guide with: install-docs --plain installation | less. Install with recpart, recstrap and recsetup as the guide's manual steps say."
- New `install-docs --plain <slug>` prints a page as wrapped plain text, with links as `[n] target` lines. `--pages` already lists the slugs (`install-docs/src/main.tsx:41-44`).
- The CLIs are the accessible install path. The full-screen helper apps stay available but are not the documented path for speech.

**Carrying the choice into the installed system**

- New recsetup request field `accessibility: [speech, braille]`. It becomes a plan step `recipe-system-setup accessibility speech|braille` in `distro/builder/guest/installed/system-setup.sh`.
- That step depends on the flavour:
  - **Base install (no desktop):** it installs `console-reader` into the target and enables `espeakup` and/or `brltty`. The base has no `pipewire-alsa`, so espeakup's ALSA `default` is the card.
  - **Desktop install:** `speech` writes `speech = on` to `/etc/reclogin.conf` and the session screen-reader defaults (section 4). It does not enable `espeakup`. On a desktop, espeakup would reach the card through `pipewire-alsa`, which is silent before login, and it would hold the device against the greeter's worker. The greeter's own speech replaces the console path there. `braille` still installs `console-reader` and enables `brltty`, which needs no sound device.
- The plan line says so on a desktop: "Console speech (espeakup) is not turned on with a desktop: the login screen speaks by itself. To use it anyway, install console-reader and enable espeakup; it speaks only while no PipeWire holds the card." That is the override: nothing blocks it, and the line says what to expect.
- When `install-ux` started in accessible mode, `system-setup` and the guide's recsetup example preset this field from the kernel tokens.
- An installed system's boot entries get `rec.speech=1` only through the setting above, never by default.

### 6. Input methods (X-05)

**New group `recipes/input-methods.rhai`**

- glibc: `fcitx5`, `fcitx5-qt`, `fcitx5-gtk`, `fcitx5-configtool` (with `kcm-fcitx5` on Plasma), `fcitx5-chinese-addons`, `fcitx5-mozc`, `fcitx5-hangul`.
- musl: `fcitx5`, `fcitx5-qt`, `fcitx5-gtk3`, `fcitx5-gtk4`, `fcitx5-configtool`, `fcitx5-chinese-addons`, `fcitx5-anthy` (no mozc in Alpine), `fcitx5-hangul`.
- deps: `desktop-libs`, `fonts-cjk`.
- The group goes into the `fonts` category part, so the install medium carries it offline. It is not in the default `[desktop] recipes` list.

**Switching on**

- New recsetup setup action `input-method fcitx5`, written by `system-setup.sh`. It is planned automatically when the chosen locale's language is `zh`, `ja` or `ko`, and can be requested explicitly for any other.
- Plasma (Wayland): sets `[Wayland] InputMethod=/usr/share/applications/org.fcitx.Fcitx5.desktop` in `/etc/xdg/kwinrc`. That replaces `plasma-keyboard` as KWin's input method. fcitx5's own on-screen keyboard is not equal to `plasma-keyboard`, so the step's plan line says so: "The on-screen keyboard is replaced by Fcitx 5. Switch back in System Settings, Keyboard, Virtual Keyboard." Like every plan line, it stays English (section 2).
- LXQt (X11 on XLibre): `XMODIFIERS=@im=fcitx`, `QT_IM_MODULE=fcitx`, `GTK_IM_MODULE=fcitx` in `/etc/profile.d/input-method.sh`, plus fcitx5's own autostart entry. Onboard keeps working beside it.
- The default engine in `/etc/xdg/fcitx5/profile` follows the locale: pinyin for `zh_CN`/`zh_SG`, chewing or zhuyin for `zh_TW` (add `fcitx5-chewing` to both seeds), mozc or anthy for `ja`, hangul for `ko`. The keyboard layout comes first, so Ctrl+Space switches between them.
- The login screen does not need an input method. User names are ASCII by recsetup's own check (`check_username`), and passwords are typed on the layout.

### 7. Accessible Qt apps (REC-25, RDS-16)

**Kit**

- `ClickLabel` is removed. `LinkButton` (a flat `QPushButton` with the link look and a focus frame) replaces it in all 32 uses. A screen reader then announces it as a button, with its text as the name. The old class is not kept.
- `Tile`: accessible name is the program's name, role graphic.
- `StepMark`: accessible name "Step %1, %2", where the state is a word (waiting, running, done, skipped, failed), updated with `QAccessibleEvent(NameChanged)`.
- `Card`: its tone is also given as a word in `accessibleDescription` (in use, needs you, ready, went wrong). Where a card has no visible tone word, one is shown, so state is never carried by colour alone.
- `ElidedLabel`: accessible name is always the full text.

**Recipe**

- Each Install, Update or Remove button gets the accessible name "Install %1" and so on (R60).
- Browse's grid of labels becomes a list or grid of focusable items with names.
- A failure is announced through an accessible alert on the failure panel.

**Recdirstat**

- `DiskMap` takes `Qt::StrongFocus`. Arrow keys move the selection: Left and Right between siblings in size order, Down or Enter into a folder, Up or Backspace to the parent. Each move updates the accessible name ("Videos, folder, 41 GB, mess: build leftovers") and emits a name-changed event.
- Tab moves from the map to the list. The map's "kind" also shows as a short text label or a pattern, not only a colour.
- In Recdirstat Settings: "Start in the list view". It is on when `QAccessible::isActive()` at first start.

**A check that stays**

- In story builds (`LEVITATE_STORIES`), each story also walks the accessibility tree. It fails when a focusable widget has an empty accessible name, or when a story has a widget that is focusable by mouse but not by Tab.

**Translations**

- See section 2. `i18n/*.ts` and a `QTranslator` in each `main.cpp`.

## Changes by component

| Component | Change |
|---|---|
| `distro/variants/levitate/distro.toml` | `glibc-all-langpacks` replaces the minimal pack and the 13 langpacks |
| `distro/builder/os-recipes/fedora-rpm-package-effects.rhai` | delete `locale-archive.real`; check `locale-archive` is a regular file |
| `distro/variants/_shared/kconfig` | `CONFIG_ACCESSIBILITY=y` and the speakup modules (USB serial drivers are already set) |
| `tools/recstrap/src/bin/recsetup/target.rs` | read `locale-archive` names; musl accepts well-formed unlisted names |
| `tools/recstrap/src/bin/recsetup/plan.rs`, `request.rs` | warning for an unlisted musl locale; new request fields `accessibility` and `input_method`; automatic input method for zh, ja, ko |
| `distro/builder/guest/installed/system-setup.sh` | new actions `accessibility speech\|braille` (espeakup only without a desktop) and `input-method fcitx5` |
| `distro/builder/src/default_set.rs` | `LIVE_NETWORK` becomes `LIVE_GROUPS` with `console-reader` |
| `distro/builder/src/release.rs` | `BootRole::Accessible` with its tokens and menu text |
| `tools/reciso/src/lib.rs` | `beep yes` in `loader.conf` |
| live overlay (`distro/builder/os-recipes/live-overlay.rhai`) | start espeakup and brltty only under `rec.speech` / `rec.braille` |
| `distro/contract/src/install_ux.rs`, the `install-ux` launcher | the accessible mode: plain shell with a three-line note |
| `recipes/console-reader.rhai` (new), `recipes/input-methods.rhai` (new) | groups with pins for both libcs; espeakup built from source on musl |
| `recipes/login-screen.rhai` | writes `fallback-fonts.list` per OS |
| `tools/reclogin` | fallback fonts; system language (`LC_MESSAGES`, else `LANG`) in `State`; `tr!` catalogs; new `reclogin-speech` binary on `plughw`, linking alsa-lib; `Say`; `speech`, `speech-card`, `large`, `contrast` keys; Super+Alt+S, plus, C; protocol version bump; README and `docs/reclogin*.md` decisions updated |
| `tools/tui/kit/core` | `i18n.ts` (`t`, `tn`, lookup rule); catalogs embedded |
| `tools/tui/apps/*` | strings through `t()`; `install-docs --plain` |
| `distro/builder/install-split-pane` | a Ctrl-<char> "language" host key in the key bar; `setfont`; restarts only the docs pane; key-bar notice with the `export LANG=` line for the shell |
| `tools/gui/kit` | `LinkButton` replaces `ClickLabel`; accessible names on `Tile`, `StepMark`, `Card`, `ElidedLabel`; `counted()` removed together with adding `kit_en.ts`; accessibility check in stories |
| `tools/gui/{recipe,recab,disk,updater}` | `QTranslator`; always-loaded English numerus catalog `<app>_en.ts`; per-action accessible names; keyboard map; list-view default under a screen reader; class-based translated summaries |
| `xtask` | `cargo xtask i18n extract` and `i18n check` (check runs in CI; it also fails on a `%n` string without English plural forms) |
| `docs/desktop-todo.md`, `docs/reclogin.md` | decisions 8 and 12 and the screen-reader line rewritten to what is decided now |

## Installed 1.0 systems

**How each piece travels.** Three routes reach an installed system, and one piece has none today:

- **The base release** (`base.tar.zst`, kernel and initramfs in `boot.tar.zst`). On A/B it arrives with `recab update`: `recupdate fetch`, a copy of the booted root, `recipe --system apply-release` into the other root, the other root's kernel and initramfs, then `boot-other` (`tools/recab/src/update.rs:1-17`). On a mutable install it arrives with `recupdate apply`. The 1.0 recab and recupdate do this; neither needs a change from this topic.
- **Recipe groups** (`rec-apps`, `login-screen`, `console-reader`, `input-methods`). `recipe --system install <group>`. On A/B this writes into the other root, never the booted one, and the change is live after `recab boot-other` and a restart (`tools/recipe/README.md:34-53`). Groups that are part of the release (`recipes.tar.zst`) also move with `recab update` and `recupdate apply`.
- **Files under `/etc`** (enabled services, `reclogin.conf`, input-method defaults). On a mutable install: written directly. On A/B 1.0 the booted `/etc` is read-only, but the other root's `/etc` is mounted read-write. The 1.0 route is the one the user docs already give: write into `/run/recab/other/etc`, then `recab boot-other` and restart (`docs/content/src/content/01-getting-started/07-post-installation.ts:33`). Caveat: a `recab update` or `recab copy` before that restart overwrites the edit (LEV-08, topic 14). Once topic `01-per-machine-state` lands, these writes work on the booted root directly.
- **Not delivered by anything: the Recab app (`recab-gui`) and the Updater (`updater-gui`).** recab and its app ship outside `base.tar.zst`. The installer copies them from recsetup's A/B-only and mutable-only trees (`distro/contract/src/schema.rs:282-310`), and `rec-apps` leaves out every file with "recab" or "updater" in its path (`recipes/rec-apps.rhai:6-11`). So the translations and accessibility changes in those two apps never reach an installed 1.0 system. Planned route (D9): `rec-apps` installs `recab-gui` on A/B systems and `updater-gui` on mutable ones, choosing by the installation kind Recipe already asks recab for. The installer then installs `rec-apps` and stops copying those files from its trees. Until that lands: the two apps stay English and keep today's accessibility on 1.0 systems, and only a reinstall from a newer ISO changes that. The release notes say so.

**Per piece**

- **Locales (LEV-13).** `glibc-all-langpacks` is in the base, so it arrives with the next base release: `recab update` on A/B, `recupdate apply` on mutable. The person then picks the language per user in Plasma's Region & Language or LXQt's locale settings. Both write under `~/.config`, which works on a read-only `/etc`. A system-wide `LANG` change on A/B 1.0 goes into `/run/recab/other/etc/locale.conf` as above, or works directly after topic 01.
- **Input methods (X-05).** `recipe --system install input-methods` once the catalog with the group is published. Then switch it on per user: Plasma System Settings, Virtual Keyboard, Fcitx 5. On LXQt, the user's session environment plus the autostart entry. The user docs page "Typing Chinese, Japanese or Korean" gives the lines. System-wide defaults on A/B 1.0 go through the other root's `/etc`.
- **Login screen (X-03).** The `login-screen` group is updated through Recipe. After that, Super+Alt+S at the login screen turns speech on for that boot, with no file written. `speech = on` for every boot goes into the other root's `/etc/reclogin.conf` on A/B 1.0, or directly on mutable.
- **Console speech (OS-36).** The live medium needs a new ISO. An installed base system needs the speakup kernel first, which comes with the next base release (`recab update` or `recupdate apply`). Then `recipe --system install console-reader`, and enable `espeakup` and `brltty`. On A/B 1.0 enabling means linking the services in the other root: `systemctl --root=/run/recab/other enable espeakup.service brltty.service` on LevitateOS, `ln -s /etc/init.d/espeakup /run/recab/other/etc/runlevels/default/` (and the same for brltty) on AcornOS, then `recab boot-other` and restart. The "Speech and braille" user docs page gives these lines.
- **Qt apps and translations (REC-25, RDS-16, X-04).** Recipe and Recdirstat come in `rec-apps`, a prebuilt tree pinned by a recipe, and update through Recipe. The Recab app and the Updater do not; see above and D9. The TUI only matters on the live medium.
- No reinstall is needed, except for the Recab app and the Updater until D9 lands.

## Verification

**Local VM scenarios**

All run as libvirt session domains, on both variants unless marked. Add each to `distro_contract::ScenarioId`. No unit tests are planned: the checks below are scenarios, fail-before steps inside them, existing story harnesses and quick CI checks.

Speech is proven by sound, not by a running process. The domain's sound device uses libvirt's file audio backend (`<audio type='file'>`), and the scenario checks that the captured WAV holds non-silent samples in the window where speech is expected.

- **`locales`** (LevitateOS): install with `pl_PL.UTF-8`, then again with `ja_JP.UTF-8`. In the target: `locale` shows no error, `date` prints the Polish or Japanese date, and `recsetup inspect locales` lists over 300 names. Also in the target: `usr/lib/locale/locale-archive.real` is absent, and `locale-archive` has one link. On both roots of an A/B install, the archive is about 230 MB, not 460 MB. Fail-before: on today's ISO the same request is refused (`plan.rs:293-298`). AcornOS: install with `pl_PL.UTF-8`; the plan shows the musl warning and succeeds.
- **`live-accessible`**: boot the Accessible entry with a sound device (`ich9-intel-hda`) attached. Check that `speakup_soft` is loaded, `espeakup` and `brltty` run, `install-split` is not running, the note is printed on `tty1`, and `install-docs --plain installation` prints text. The captured audio is not silent. Boot the default entry: none of them run, and the capture is silent.
- **`install-accessible`**, two installs from the Accessible boot with `accessibility: [speech]`:
  - **Desktop** (Plasma and LXQt, `pipewire-alsa` present): `/etc/reclogin.conf` has `speech = on`, `espeakup` is not enabled, `reclogin-speech` runs at the login screen, and the captured audio is not silent there. Fail-before inside the scenario: first start the worker with its device forced to ALSA `default`; the capture stays silent. That proves the `plughw` path is what makes it speak. Then log in: the worker is gone, Orca runs, and the capture is not silent again (PipeWire got the device). Then switch user back to the greeter: it speaks again, or the greeter shows "the sound device is in use by another session". Either is recorded; the first is the goal.
  - **Base** (no desktop): `espeakup` is enabled, and the capture is not silent at the text login prompt.
- **`input-method`**: install with `ja_JP.UTF-8`. After login, `fcitx5` runs in the session. On Plasma, `kwinrc` names fcitx5. On LXQt, the session has `XMODIFIERS=@im=fcitx`.

**Headless checks** (no VM)

- reclogin `--render-png` stories:
  - a German catalog;
  - a Japanese full name in the user list (fallback font drawn, no empty boxes);
  - the large and high-contrast looks.
- A speech stand-in for `reclogin-speech` records every `Say` line. A story types a password and checks that no typed character appears in the record, only "star".
- TUI stories under a test pseudo-language (`xx`, every string lengthened by 40%), to catch truncation, and under German.
- Qt story builds with the accessibility-tree check from section 7. An English story checks that a count of one reads "1 program", not "1 program(s)" (the English numerus catalog is loaded).

**CI (quick)**

- `cargo xtask i18n check`, including the English plural-forms check.
- The existing compile checks.

## Owner decisions

- **D1.** Ship `glibc-all-langpacks` on LevitateOS, replacing decision 8's 13 langpacks? **Recommended: yes.** It costs about 15-25 MB in the ISO and about 230 MB in each root (229,754,784 bytes measured; `locale-archive.real` deleted).
- **D2.** Ship fcitx5 as a Recipe group, installed and switched on automatically for zh, ja and ko locales, and on request otherwise? This replaces decision 8's "no input methods". **Recommended: yes.** It is not in the default set for other languages. Japanese on AcornOS uses anthy, because Alpine has no mozc.
- **D3.** Which languages get catalogs first, and who translates? Machine-drafted catalogs are a development aid only, and must not ship before a fluent person reviews them. Guide pages (`docs/content`) and right-to-left layout are deferred. **Recommended:** build the mechanism now, ship English plus the languages a reviewer exists for. Keep the guide in English until the website is translated.
- **D4.** CLI output and "Copy for agent" text stay English, with one line naming the person's language? **Recommended: yes.**
- **D5.** Console speech on AcornOS: build `espeakup` from source in the `console-reader` group, or use BRLTTY's own speech (keyboard review, eSpeak NG driver) with no espeakup? **Recommended:** build espeakup. It is small C, and gives the same speakup keys on both OSes.
- **D6.** Reverse the reclogin decision "no screen reader in the first version" with the self-voicing greeter and the Super+Alt+S toggle, plus large-text and high-contrast keys? **Recommended: yes.** Without it the Orca desktop cannot be reached without sight.
- **D7.** Reverse reclogin decision 12 so the screen follows the system's language? It still has no picker. **Recommended:** yes, follow `LC_MESSAGES`, else `LANG`, from `/etc/locale.conf`, keep no picker.
- **D8.** Add the Accessible boot entry as the second menu entry, with `beep yes`? It costs one more UKI on the ISO. **Recommended: yes.**
- **D9.** How the Recab app and the Updater reach installed systems. Today nothing updates them. **Recommended:** `rec-apps` installs `recab-gui` on A/B and `updater-gui` on mutable systems, by the installation kind, and the installer installs `rec-apps` instead of copying them from recsetup's trees. Topics 22 and 24 touch the same files and should agree. Until then: reinstall, stated in the release notes.
- **D10.** On desktop installs, the `speech` choice does not enable espeakup; the greeter speaks and Orca takes over after login. espeakup stays for installs without a desktop. **Recommended: yes.** Enabling both would fight over the one sound device.

## Dependencies and rough size

- **Needs:** nothing for 1.0 A/B `/etc` settings: the other-root route works today. `01-per-machine-state` makes them direct on the booted root. D9 for the Recab app and the Updater. Republishing the prebuilt kernels for the speakup options. The release-notes and docs topic for LEV-16 (dropping the "13 locales" limit) and for the new user docs pages ("Speech and braille", "Typing Chinese, Japanese or Korean").
- **Touches:** `10-guest-and-login-security` (reclogin protocol and sandbox: one new `reclogin-speech` binary in the `audio` group, Landlock read access to the font list) and `11-live-media-hardening` (the live overlay and boot entries).
- **Unblocks:** release item 19 in the audit (accessibility and languages), and gui-ux-gaps X24, X25, R60, R63, S53, S54 and D62.

**Size: XL overall**, in four parts that can land separately:

| Part | Size |
|---|---|
| Locales (LEV-13) | S |
| Input methods (X-05) | M |
| Console speech and braille (OS-36) | M |
| Login screen speech, fonts, contrast (X-03) | L |
| Qt accessibility (REC-25, RDS-16 accessible part) | M |
| Catalog mechanism across reclogin, TUI and Qt (X-04, REC-25 and RDS-16 translations) | L, excluding translation work itself |

## Review response

One reviewer, verdict "accept with changes". Each claim was checked against the code before answering.

- (major) Login-screen speech names no sound device; `pipewire-alsa` makes ALSA `default` silent before login; espeakup, the worker and PipeWire compete. **Accepted.** Confirmed in both desktop locks (`pipewire-alsa`, `pcaudiolib`). Section 4 now has a separate `reclogin-speech` binary that writes `espeak-ng --stdout` samples to `plughw:CARD=<id>` through alsa-lib, never `default`, and a table of who owns the device when. Section 5 no longer enables espeakup on desktop installs (D10). `install-accessible` now proves speech by captured audio, with a fail-before step on ALSA `default`, and covers switch user.
- (major) Speakup kconfig lacks `CONFIG_ACCESSIBILITY=y`, so olddefconfig would drop it and `linux-compile.rhai` would stop; USB serial is already set. **Accepted.** Confirmed at `drivers/accessibility/Kconfig:19,34`, `linux-compile.rhai:58-62` and `_shared/kconfig:382-388`. `CONFIG_ACCESSIBILITY=y` added; the USB serial item dropped.
- (major) Removing `counted()` gives English users "1 program(s)". **Accepted.** Each app always loads an English numerus-only catalog (`<app>_en.ts`, `kit_en.ts`); `counted()` goes only in that same change; `i18n check` fails on a `%n` string without English forms; a story checks "1 program".
- (minor) install-split is `distro/builder/install-split-pane`, has a key bar and Ctrl-<char> keys; F2 would steal a pane key; restarting the shell loses install state. **Accepted.** Confirmed at `src/main.rs:54-59`. Now a free Ctrl-<char> host key in the key bar, only the docs pane restarts, the shell gets a key-bar notice with the `export LANG=` line, and the component has its own row.
- (minor) Enabling services on A/B 1.0 needs writable `/etc`; base arrives by `recab update` on A/B, not `recupdate`. **Accepted, with a correction.** Update paths now named per kind (`update.rs:1-17`). Enabling does not have to wait for topic 01: the other root's `/etc` is writable and the user docs already use it (`07-post-installation.ts:33`, `tools/recipe/README.md:34-53`). The exact commands are given, with the LEV-08 caveat.
- (minor) `locale-archive` and `locale-archive.real` are a hard-linked pair; a broken link doubles the size. **Accepted.** `package_effects` deletes `locale-archive.real`; the `locales` scenario checks it is absent; D1 now says 230 MB, measured.
- (minor) The Accessible entry adds a whole UKI; the refusal already names `recsetup inspect locales`. **Accepted.** UKI cost counted in section 5 and D8; the refusal text marked unchanged (`plan.rs:297`).
- (minor) The greeter should read `LC_MESSAGES` before `LANG`; plan lines will be English inside translated front ends. **Accepted.** The greeter reads `LC_MESSAGES`, else `LANG` (beside `time_locale()`, `host.rs:22-36`). Section 2 now says plainly that plan lines stay English and only section names are translated.
- (brief) recab ships outside `base.tar.zst`. **Added.** Checked: recab and the Recab app are copied by the installer from recsetup's trees (`schema.rs:282-310`), and `rec-apps` filters them out (`rec-apps.rhai:6-11`). Nothing updates the Recab app or the Updater on 1.0; the note says so, plans a route (D9) and says a reinstall is needed until then. recab itself is not changed by this topic.

