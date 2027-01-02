# The recipes to write: plan (2026-11-11)

> 2026-11-15: where this plan says the images carry the desktop programs, or that groups are planned, it is superseded: the desktop, Firefox, audio, network, Bluetooth, printing, firewall and fonts are group recipes in `recipes/`, installed by `recsetup apply` from the medium's package cache, each with a receipt. System groups change only with a system release; apps and tools update from their recipe, shipped or your own. See docs/product-handoff.md §2.4 / docs/release-engineering.md. Unbuilt, not run.

What the official source, [`recipes/`](../recipes/), should hold first: the
basics, every toolchain a build needs, and the desktop programs the images
leave to Recipe. About fifty recipes in four layers. Each layer needs the one
before it, so the order of the layers is the order of work.

Layer 1 is written and checked. The first five build-tool recipes are also
written, with the sandbox blockers recorded below. The "how" of the remaining
recipes is what is expected of the project's releases and has not been checked
recipe by recipe.

This plan is kept here, not in `recipes/`: an image carries that repository
as it is, and any change to it moves the commit its index names.

Related: [where recipes come from](recipe-sources.md),
[how a program carries its libraries](recipe-self-contained-packages.md),
[what the images ship themselves](desktop-todo.md) (section 5 and
decision 13).

## How a recipe gets its program

| Form | Meaning | State |
|---|---|---|
| Static release | upstream publishes one program that needs nothing from the system; the recipe downloads and checks it | works today |
| Tools | upstream's own build of a toolchain, used inside the sandbox only, published as `tools` | works today |
| From source | built in the sandbox; the package carries its libraries | works as helpers a recipe calls; C only until `gxx` exists |
| Upstream's build of a desktop program | a glibc program linked elsewhere | runs on LevitateOS only, and against the carry rule; see "What blocks what" |

## 1. Command-line tools

Static releases. Nothing new is needed in Recipe.

| Recipe | What it is | Done |
|---|---|---|
| `ripgrep` | text search | yes |
| `fd` | file finder | yes |
| `bat` | file viewer with highlighting | yes |
| `fzf` | fuzzy picker | yes |
| `jq` | JSON on the command line | yes |
| `eza` | directory listing | yes |
| `zoxide` | directory jumping | yes |
| `delta` | readable diffs for git | yes |
| `btop` | system monitor | yes |
| `micro` | terminal text editor | yes |
| `gh` | GitHub from the terminal | yes |
| `rclone` | cloud storage sync | yes |
| `uv` | Python and its packages, self-contained | yes |

## 2. Toolchains and build tools

Each publishes `tools` and is only ever named under `build_deps`. A front end
hides them unless asked. They put nothing on the system PATH. The programs a
person or a coding agent types at a shell prompt are the system groups of
section 2a, `dev-tools`, `dev-c`, `dev-rust` and `dev-node`; the rows below
(`gxx`, `go`, `python`, `cmake`, `ninja` and the planned `rust`, `node`,
`git`, `archivers`) stay what they are, build-only toolchains.

### 2a. Developer command-line tools on the system PATH (2026-12-14)

Group recipes of the same kind as `spelling` and `libreoffice`: the packages
are the distribution's own builds, pinned by `cargo xtask base lock` and
`base groups`, installed into the system root with a receipt. All three systems:
LevitateOS from Fedora 45 (glibc), AcornOS from Alpine v3.25 (musl) and EmberOS
from Rocky Linux 10.3 (glibc). On EmberOS `dev-tools` comes without the libsecret
credential helper, and the plain `pkg-config` command works from its next release
on.

| Recipe | In the default set | What it adds | Download (Fedora / Alpine) |
|---|---|---|---|
| `dev-tools` | yes, both systems | git (with the libsecret credential helper), patch, file, rsync, tree, wget, strace, make, zip and unzip, xz, zstd and bzip2, lsof, the openssl command, dig, nc | 9.3 / 7.2 MiB added to the default set (git-core, bzip2, unzip, file and openssl were in the locks already and now sit in `desktop-libs`) |
| `dev-c` | no | gcc and g++ (cc, c++), binutils, libc and kernel headers, pkg-config, gdb | 97.5 / 96.4 MiB |
| `dev-rust` | no; needs `dev-c` | rustc, cargo, rustfmt, clippy | 86.8 / 90.2 MiB |
| `dev-node` | no | Node.js 26 with `node`, `npm`, `npx` | 21.6 / 24.3 MiB |

On LevitateOS `git` is Fedora's `git-core`, not the `git` meta package, which
adds the Perl scripts (send-email, svn, cvs, gitweb) and Perl itself. Node.js
is the newest major each repository carries: Fedora 45's `nodejs26` stream
(`nodejs`, unversioned, is 22 there), Alpine v3.25's `nodejs` (26.15). Fedora
installs `node`, `npm` and `npx` through `alternatives`; the versioned
packages ship them as plain files, so they are on the PATH under those names.
`nc` is linked to `ncat` by the recipe on LevitateOS, as the package's
post-install script would.


| Recipe | What it gives a build | Note | Done |
|---|---|---|---|
| `gxx` | C++ compiler and its headers | 14.3.1-4.4.el10; matching image support paths, C++20 build/run verified | yes |
| `rust` | rustc and cargo | in the build image today; as a recipe it moves without a new image; the `dev-rust` group (2a) is the toolchain on the system PATH | |
| `go` | the Go toolchain | 1.27.4; standard-library compilation, linking and execution verified | yes |
| `node` | Node.js and npm | build-only; the `dev-node` group (2a) is Node.js on the system PATH | |
| `python` | a self-contained Python | 3.14.10+20261026; database, compression, SSL and subprocess script verified | yes |
| `zig` | Zig, also a C and C++ compiler | a possible second route to C++ | |
| `jdk` | Java (Temurin) | | |
| `cmake` | build system | 4.4.5; C configure, Make build and executable verified | yes |
| `ninja` | build runner | 1.13.2; C build rule and executable verified | yes |
| `meson` | build system | needs `python` | |
| `perl` | needed by OpenSSL's and autotools' builds | the build image has none | |
| `autotools` | autoconf, automake, libtool, m4 | needs `perl` | |
| `bison-flex` | parser generators | | |
| `nasm` | assembler | codecs | |
| `archivers` | the xz, zstd and bzip2 programs | the build image lacks them | |
| `git` | fetching a source by commit | | |

### Sandbox checks of the first build tools (2026-11-11)

All five recipes pin their archives and every regular payload file, declare
only a `tools` output, and require no caller defines. These are build image
tools, separate from commands activated into the host profile.

The compiler image remains the one pinned in
`.artifacts/recipe-htop-20261110/inputs.json`. Those initial checks used maintained
Ginux `cec0613f`, including upstream `cfebfdab`, and Recipe `68b17a5`. Logs and
consumer definitions are under `.artifacts/recipe-toolchain-fix/` and
`.artifacts/recipe-toolchain-wave/proofs/`. No image or VM was built.

The pin refresh to Ginux `fbf8e1f9` (upstream `e16946a1`) passed all 146 standalone
managed cases and five immutable SDK consumers. Recipe `ee8c6f4` records the new
runtime pins and the formatting correction. Receipts are under
`.artifacts/recipe-pin-refresh-fbf8e1f9/`.

| Tool | Verified consumer workload | Remaining limitation |
|---|---|---|
| `gxx` | Actual `build_deps` consumer compiles and runs a C++20 program using vector, string and iostream. | Requires the matching Rocky GCC 14.3.1 compiler image; its launchers preserve the image's support-file search paths. |
| `cmake` | A separate immutable SDK consumer configures a C project with the image GCC and Make, builds it and runs its executable. | Uses the pinned shared compiler image. |
| `ninja` | Actual `build_deps` consumer executes a C compilation rule and runs the resulting program. | Uses the image C compiler. |
| `go` | The final recipe verifies all 6,064 SDK files and publishes its tools. Both an actual `build_deps` consumer and a separate immutable SDK consumer build, link and run a program importing fmt with CGO disabled. | Uses the pinned toolchain without automatic downloads; broader cgo compatibility is not claimed. |
| `python` | A separate immutable SDK consumer executes a script using JSON, zlib/bz2/lzma round trips, SQLite, SSL and a subprocess. | Public CA PEMs are accepted; PEMs containing private-key markers remain refused. |

Ginux now accepts checked GNU restore headers and long links, keeps Go thread
signal state in the configured catalog, implements virtual process groups and
masked ppoll through the existing signal completion owner, handles descriptor
close-on-exec ioctls and real child wait resource counters, and permits 32 bounded
channel objects for nested builds. Shared owned-file mappings support Go linking;
executable pins reject live shared mappings, and checkpoints quiesce mapped writers.
Upstream native privilege reduction, deferred SIGCHLD and catalog semantics are
retained. Recipe emits upstream's normalized audit enablement form and pins the
reviewed configured contract digests.

CMake and Go have a 30-minute declared limit for complete SDK extraction and
checking. CMake, Go and Python publish verified owned work directories directly,
avoiding a second SDK copy. The Go build SDK omits upstream test fixtures,
including their published private keys; credential filtering remains enabled.

## 3. Libraries

Each publishes `sdk`, is never installed, and is carried by what links it.
Both desktops are Qt, so the Qt path is built and GTK is left out.

| Group | Recipes |
|---|---|
| Base | `zlib`, `zstd`, `xz`, `openssl`, `sqlite`, `pcre2`, `expat`, `libxml2`, `ncurses` |
| Text and images | `freetype`, `harfbuzz`, `fontconfig`, `icu`, `libpng`, `libjpeg-turbo`, `libwebp` |
| Desktop | `glib`, `dbus`, `libxkbcommon`, `wayland`, `libxcb` and the X11 set |
| Qt | `qtbase`, `qtsvg`, `qtwayland`, `qtdeclarative` |
| Media | `ffmpeg`, `libass`, `alsa-lib`, `pipewire` (client side) |
| Documents | `poppler` |

`ncurses` exists as a trial recipe (`.artifacts/recipe-carry-trial/recipes`).

`qtbase` is the one that matters most. Built by its own recipe it can find its
plug-ins relative to its libraries, which removes both workarounds the Qt
trial needed with a distribution's Qt (a starter script, and blanking the
built-in folder).

## 4. Desktop programs

What the images lack and leave to Recipe, from the desktop notes: a PDF
viewer, an image viewer on LevitateOS, a media player; then office, mail,
chat, graphics and developer tools.

| Need | Recipe | Form | Note | Done |
|---|---|---|---|---|
| PDF viewer | `qpdfview` | from source: Qt, poppler | small; Okular needs about twenty KDE libraries first | |
| Image viewer | `gwenview` | Fedora `gwenview` (LevitateOS) | replaces the `qview`-from-source plan; KDE image viewer | written 2026-12-13, not run |
| Video player (LevitateOS) | `haruna` | Fedora `haruna` | Qt/QML player on libmpv; H.264/HEVC need the `codecs` recipe | written 2026-12-13, not run |
| Media player (AcornOS) | `mpv` | Alpine `mpv` (base package) | replaces the `mpv`-from-source plan; menu entry and on-screen controls come with the base package, yt-dlp not pulled | written 2026-12-13, not run |
| Process viewer | `htop` | from source: ncurses | the trial recipe, nearly done | |
| Editor | `helix` | from source: Rust | | |
| Office (LevitateOS) | `onlyoffice` | ONLYOFFICE Desktop Editors 10.0.0 x86_64 RPM from GitHub | replaces the unversioned upstream plan; glibc only (LevitateOS) | written 2026-12-13, not run |
| Office (AcornOS) | `libreoffice` | Alpine `libreoffice` parts (writer, calc, impress, draw, math, qt6) | replaces the unversioned upstream plan; musl (AcornOS); the owner chose it 2026-12-14, OnlyOffice cannot run on musl | written 2026-12-14, not run |
| Music | `spotify` | Spotify 1.3.4.258 .deb from repository.spotify.com | LevitateOS only; proprietary, fetched not redistributed | written 2026-12-13, not run |
| Mail | `thunderbird` | upstream's build | | |
| Chat | `element` | upstream's build | | |
| Code editor | `vscodium` | upstream's build | | |
| Drawing | `krita` | upstream's build, later from source | | |
| Codecs | `codecs` | RPM Fusion's `libavcodec-freeworld` (full FFmpeg) in /usr/lib64/ffmpeg, with the libraries it needs | LevitateOS only; open source, covered by patents in some countries | written 2026-11-16, never run |
| Games | `steam` | upstream's launcher from Valve, with Fedora packages and the `lib32` group | LevitateOS only; proprietary | written 2026-11-15, never run |

Steam (written 2026-11-15) is a system recipe, not a carried package: it
puts Valve's launcher, menu entry, icons and controller rules into the system
root, fetched from Valve's own server by SHA-256 and never redistributed, and
needs the hidden `lib32` group, the 32-bit libraries Steam and its runtime
load, taken from Fedora 45 at the versions of the system's own 64-bit builds.
The lists follow Fedora's own Steam package (RPM Fusion) and Valve's
requirements; each recipe says where each entry comes from. AcornOS gets no
Steam recipe and no workaround: its musl base cannot run a glibc program
(product handoff, section 2.5). The Steam client updates itself in the home
folder and cannot be set to manual; Recipe updates the launcher, the rules and
the libraries. With the image's Mesa drivers it is meant for AMD and Intel;
NVIDIA's proprietary driver is a recipe still to write (left for now by the
owner on 2026-11-16; see docs/desktop-todo.md decision 5), and it must bring its
32-bit libraries. Whether Steam starts, logs in and runs Counter-Strike 2 is
to be tried on real hardware.

Gwenview and Okular, named in the desktop notes, come after `qview` and
`qpdfview`: they need the KDE libraries as `sdk` recipes, which is a layer of
its own.

## 5. AI tools, editors and browsers (requested 2026-11-13)

Research with every source URL: the session's research notes (CLI agents and
desktop apps, 2026-11-13). Every recipe here is upstream's build, pinned.

What the shipped recipes hold today: `recipe list`, or `recipes/index.json`.
This table is the plan, not the status; a missing program gets a recipe you or
your agent write.

| Program | Recipe | Upstream build |
|---|---|---|
| OpenAI Codex CLI | `codex` | 0.167.2, static musl: both variants |
| opencode CLI | `opencode` | 1.19.5, glibc and musl builds |
| pi (Mario Zechner) | `pi` | 1.5.2, glibc only upstream |
| Claude Code | `claude-code` | 2.1.323, glibc and musl builds; proprietary |
| Muse (Meta) | `muse` | 1.4.18-R8587.1, static; Meta's channel only serves the current version |
| Gemini CLI | `gemini-cli` | 0.68.0, Node package only: needs `node` first |
| Zed | `zed` | 1.28.1 tarball, glibc; loads Vulkan and Wayland at run time |
| Delta (Zed Industries) | `delta-zed` | public beta since 2026-09-16; exact download not found yet |
| Antigravity App | `antigravity` | 2.31.2 Electron tarball, glibc, carries its own runtime (the user's "ADE") |
| Antigravity IDE | `antigravity-ide` | 2.7.0, VS Code fork |
| opencode desktop | `opencode-desktop` | 1.19.5 AppImage/deb/rpm, Electron |
| Claude desktop | `claude-desktop` | 5.11492.0 deb (Debian/Ubuntu only), Electron; proprietary |
| Codex desktop (ChatGPT app) | `chatgpt` | 26.1106 Linux preview deb/rpm, only "latest" URLs |
| Grok Bot | `grok-bot` | 1.0.3 rpm from Cursor's feed, Electron, unsigned, setuid sandbox |
| Google Chrome | `chrome` | 159.0.8154.58-1 RPM from dl.google.com; replaces the 157-deb plan; LevitateOS only; proprietary, fetched not redistributed; carries Widevine; written 2026-12-13, not run |
| Chromium | `chromium` | Fedora `chromium` (LevitateOS), Alpine `chromium` (AcornOS); replaces the snapshot-zip plan; no Widevine, so no Netflix and no Spotify web player; written 2026-12-13, not run |
| VLC | `vlc` | 3.0.24 source only: build from source |
| Gemini desktop | none | Windows and macOS only |

The Electron and Chromium programs need GTK 3, NSS, X11/xcb, CUPS, ALSA and
(some) libsecret. Open decision: those libraries carried by Recipe (one shared
runtime from pinned Fedora packages, so they run on both variants) or shipped
in the desktop image (LevitateOS only).

## What blocks what

- **Layer 1:** nothing.
- **Layer 2:** the first five recipes are written, but the supplied sandbox
  blocks their consumer checks as recorded above. Ginux restoration, subprocess
  execution and runtime crashes, plus Recipe's public-certificate input refusal,
  must be resolved before treating these toolchains as ready for later layers.
- **Layers 3 and 4 from source:** `gxx`, `cmake` and `ninja`; then Recipe
  adding the link flags and running the carry step itself. Building Qt in the
  sandbox will take hours, and the sandbox's limits (the large link that
  failed in the first trial) will show there.
- **Upstream's builds of desktop programs:** they are glibc programs linked
  elsewhere. They run on LevitateOS, against the rule that a package takes no
  library from the host, and cannot run on AcornOS until Recipe can settle a
  program it did not link. Most are Electron or like it, the hardest case,
  because they start themselves again by their own path.
- **Every desktop program:** the menu entry, icon and file types of what
  Recipe installs must reach where the desktop looks (an open item in the
  desktop notes), and the carried C library needs a UTF-8 locale on AcornOS.

## First wave

1. Layer 1, all of it.
2. `gxx`, `cmake`, `ninja`, `go`, `python`.
3. `qtbase`, then `qview` as the first desktop program built from source.
