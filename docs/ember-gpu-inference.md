# EmberOS as a GPU inference computer: NVIDIA driver, Ollama, ComfyUI, gpu-unlock

Date: 2026-12-16. Plan only. Nothing here is built, installed or run, except the two test compiles named under "What is known". Nothing starts before LevitateOS 1.2 is published, and each step needs the owner's yes.

**Goal:** one EmberOS machine with an NVIDIA RTX 30 card that runs Ollama and ComfyUI on the GPU, stays working across system updates, and can be put back to nouveau with one command. Everything on it comes through Recipe, so the AI that runs the machine can install, update and undo each part.

**Out of scope:** AMD cards (EmberOS does not ship `amd-gpu-firmware`), containers, graphical output beyond the text console, and cards older than RTX 20.

This builds on the LevitateOS design in [26-catalog-gaps.md, section B](production-readiness-designs/26-catalog-gaps.md). Where this plan says nothing, that design holds.

## The plan in short

| Step | Result | Needs the machine with the card? |
|---|---|---|
| 1. Build NVIDIA's kernel modules for EmberOS's kernel | signed modules, published as a prebuilt | no |
| 2. Recipe `nvidia-compute` | driver, CUDA libraries and firmware installed and removable | only for the last check |
| 3. Recipe `ollama` | Ollama on the GPU, models kept outside the system | last check |
| 4. Recipe `comfyui`, and `git` on EmberOS | ComfyUI on the GPU, as a service | last check |
| 5. gpu-unlock, on this machine only | faster image generation, off by default | yes |
| 6. EmberOS becomes the system of the machine | the owner's GPU server, for two people | yes |

Steps 1 to 4 are written first, without a check in between, and then checked together in this order. The checks use an EmberOS system that is already installed, first in a VM and then on the machine with the cards. No image is built for them. Step 5 comes later, on its own.

## What is known

Checked on 2026-12-16:

- **The modules compile.** NVIDIA's open modules 620.73.04 and gpu-unlock 2.0.0 both build without errors against the EmberOS 6.18.63 build tree. Neither was loaded.
- **The kernel need not be rebuilt.** `.artifacts/kernel/ember/6.18.63-ember/build` in the main checkout is the tree of the published kernel: the checksums of its packages equal the published ones. It still holds that kernel's signing key and `sign-file`.
- **That folder is now worth keeping.** With it and `.artifacts/kernel/src/linux-6.18.63` (4.3 GB together), a new driver version needs no new kernel. Without it, the kernel must be built and published again.
- **EmberOS's kernel accepts other modules today.** Signatures are not enforced and Secure Boot must be off. Topic 19 may change that, so the modules are signed from the start.
- **Nothing in the initramfs claims the card.** It loads no graphics driver, so nouveau can be kept off from the installed system.
- **Space is enough.** An A/B root is 20 GB by default. Models and programs go to `/var`, which both roots share.

Read on the owner's machine on 2026-12-17, without changing anything:

- **Two RTX 30 cards:** an RTX 3090 (24 GB) and an RTX 3060 (12 GB), both on gpu-unlock's list of supported cards. No screen is connected to either.
- **It runs Rocky Linux 10.3,** the system EmberOS takes its userland from, with NVIDIA's open driver 620.70.10. Ollama, a llama.cpp server and ComfyUI already work there on the GPU. So the same C library and the same kind of driver files are known to work on these cards. What is new under EmberOS is the kernel (6.18 instead of 6.12) and the way the files are installed.
- **gpu-unlock 2.0.0 is already in use** and unlocked both cards at the last boot, with no GPU error in the 20 hours since. Logs of earlier boots are not kept there. Neither the speed gain nor identical results were measured.
- **The driver's file list is confirmed** from the installed packages (step 2).
- **The machine is in daily use for other work too.** The owner will empty it and set it up again from nothing (step 6).

Not known yet: whether the driver works on these cards with EmberOS's kernel.

## Step 1: the kernel modules

`cargo xtask kernel publish ember` gets a step `nvidia` after `boot`, as design 26 B1 describes for LevitateOS. Written once, it serves both systems.

- It builds NVIDIA's open modules from the pinned source archive against the existing build tree and signs them with that kernel's key.
- It packs `nvidia.ko`, `nvidia-uvm.ko`, `nvidia-modeset.ko` and `nvidia-drm.ko` as the prebuilt family `nvidia-kmod`, key `<kernel release>-<driver version>`, with the source named for the GPL offer.
- Finished steps are skipped (`state.json`), so on the present tree only `nvidia` runs.
- The pins (driver version, source checksum, checksum of NVIDIA's `.run`) stand next to the kernel pin in `distro/builder/os-recipes/kernel/metadata.rhai`. A generated `recipes/nvidia-facts.rhai` carries them to the recipe, one entry per system.

Two choices differ from a plain compute setup:

- **The display modules come along.** A headless machine needs only `nvidia` and `nvidia-uvm`. But gpu-unlock blanks the screen of the card it unlocks until `nvidia-drm` takes over. Without that module, a machine with one graphics card would lose its local text console. The owner's machine has only NVIDIA cards, so this matters there.
- **First driver version: 620.73.04.** It is the version NVIDIA names as latest, and the one that was compiled.

**Done when:** all four modules carry the kernel's signature, and a VM with the published EmberOS kernel loads and unloads `nvidia.ko` without a signature or symbol complaint. A VM has no card, so this proves the build and nothing more.

## Step 2: the recipe `nvidia-compute`

A system recipe for EmberOS only (`systems: ["emberos"]`). LevitateOS keeps its own `nvidia-driver`, which also needs the desktop and 32-bit libraries. Both import `nvidia-facts.rhai`.

**Where the files come from.** The modules come from our prebuilt. Everything else comes from NVIDIA's own `.run` file, downloaded by the user's machine from `download.nvidia.com`, checked by SHA-256, and unpacked without running it (a short text header followed by a compressed archive). We never redistribute NVIDIA's files.

**What it installs:**

| Files | Why |
|---|---|
| `libcuda`, `libnvidia-ptxjitcompiler`, `libnvidia-nvvm`, `libnvidia-nvvm70`, `libnvidia-gpucomp`, `libnvidia-tileiras` | CUDA. The running llama.cpp server loads four of these, ComfyUI at rest only `libcuda` |
| `libnvcuvid`, `libnvidia-encode`, `libnvidia-opticalflow` | video nodes in ComfyUI |
| `libnvidia-ml`, `nvidia-smi` | monitoring |
| `nvidia-modprobe`, `nvidia-persistenced` | device files; keeps the card ready when idle |
| `gsp_ga10x.bin`, `gsp_tu10x.bin`, `ucodes_ga10x.bin`, `ucodes_tu10x.bin`, under `usr/lib/firmware/nvidia/620.73.04/` | the firmware the open modules name; they do not start without it. Together about 104 MB |
| `libtirpc`, from Rocky Linux | `nvidia-persistenced` needs it and EmberOS does not have it |
| the modules, under `usr/lib/nvidia-kmod/<kernel release>/` | outside the kernel's own module folder, which stays untouched |
| `usr/lib/modprobe.d/nvidia.conf` and the load script | keep nouveau off and load the modules in order (design 26 B3) |
| a udev rule and the `nvidia-persistenced` service | create `/dev/nvidia*` at boot |
| NVIDIA's licence | |

- Everything together takes about 600 MB in each root. The other libraries these files need (C library, `libgcc`, OpenSSL) are in EmberOS.
- No CUDA toolkit is installed: Ollama and PyTorch bring their own CUDA libraries.
- Recipe refuses set-user-ID files, and `nvidia-modprobe` normally is one. It is not needed here, because the device files are made at boot by root.
- The device files are readable and writable by every account (NVIDIA's default). Anyone with a login can use the card.

**Installing and going back.** On A/B, `sudo recipe --system install nvidia-compute` writes it to the other root, and `sudo recab boot-other` with a reboot starts it. The root that worked before stays as it was, so a driver that fails to start costs one reboot. `sudo recipe --system remove nvidia-compute` brings nouveau back the same way.

**Updates.** The modules fit exactly one kernel. The recipe is therefore carried by the EmberOS release, and a new kernel brings its matching modules. An EmberOS release whose kernel has no NVIDIA modules is refused at build time, unless the owner passes the override. Otherwise a routine update would take the GPU away from this machine.

**Done when, in a VM:** install, reboot, `modprobe --resolve-alias` names `nvidia-drm` for an RTX 30 ID, the kernel's module folder is unchanged, and removal restores nouveau. That a system update carries the recipe along is checked with the release that first contains it.

**Done when, on the machine:**

1. `nvidia-smi` shows both cards after a cold boot and after a restart.
2. `/dev/nvidia0`, `/dev/nvidia1`, `/dev/nvidiactl` and `/dev/nvidia-uvm` exist without anyone logging in.
3. A PyTorch matrix test runs on each card as an ordinary account.
4. A screen plugged in shows the text console.
5. One hour of load leaves no `NVRM: Xid` line in the kernel log.
6. Starting the other root still works.

## Step 3: the recipe `ollama`

An ordinary catalog recipe, not a system one, because Ollama releases far more often than EmberOS does.

- Source: the official `ollama-linux-amd64.tar.zst`, pinned by SHA-256. Version 0.40.22 is 1.57 GB. The AMD and MLX archives are left out.
- Installed without `--system`, it goes to `/var/lib/recipe`. Both roots share it, it takes no room in them, and `recipe update ollama` needs no reboot.
- The recipe carries a ready service file and its text says how to enable it: an account `ollama` without login, models in `/var/lib/ollama/models` through `OLLAMA_MODELS`, started after the driver.
- It listens on `127.0.0.1:11434`, Ollama's default. Ollama's own port asks for no password, so it is not opened to the network (decision 3).

- **Starting and stopping need nothing from us:** Ollama loads a model at the first question and drops it after five idle minutes.
- **Two copies side by side:** Ollama has no user accounts, so whoever reaches it sees every model. For private models the service file is a template: a second copy runs as another account, with its own folder and port. A firewall rule by account lets only the person it belongs to connect, because every local account can otherwise reach every local port.

**Done when:** a model that fits in graphics memory runs fully on the GPU according to `ollama ps`. It still does after a reboot, after an Ollama update and after switching roots. Removing the recipe leaves the models in place.

## Step 4: the recipe `comfyui`

ComfyUI is a Python program with a large, fast-changing set of packages, and people add their own nodes to it. The recipe owns the program; the person's data and nodes stay outside it.

- **What the recipe holds:** the pinned ComfyUI release (0.49.0 today), its own Python 3.13, and every Python package it needs, PyTorch included. PyTorch comes from the `cu130` index, which ComfyUI's readme requires for RTX 20 cards and newer.
- **What Recipe lacks for this:** a way to pin a set of Python packages. No recipe does it yet. A small generator turns a `uv` lock file into a pins file with one address and SHA-256 per package, as `base groups` does for RPM packages. Recipe then downloads and checks them like any other source. This is the largest piece of the step, and it serves every later Python program.
- **Where things live:** the program in `/var/lib/recipe`, shared by both roots. Models, nodes, inputs and images in `/var/lib/comfyui`, through ComfyUI's `--base-directory`. Updating or removing the recipe does not touch them.
- **Custom nodes** bring Python packages the recipe cannot know. They go into a separate environment in `/var/lib/comfyui`, laid over the recipe's own with `uv`, which is already in the catalog. A broken node is undone by deleting that environment, and ComfyUI itself stays intact.
- **`git` and a compiler:** many nodes need one of them. `dev-tools` and `dev-c` gain EmberOS package lists. They are system recipes, so they arrive with an EmberOS release. ComfyUI without extra nodes does not wait for them.
- **Service:** a ready service file, as for Ollama. It listens on `127.0.0.1:8188`, ComfyUI's default.
- **Starting and stopping:** ComfyUI has no idle stop. A small proxy in front of it starts it when a page is opened or a job arrives, and stops it after some idle minutes. It never stops a running or waiting job, and an open but unused browser tab does not keep ComfyUI alive. The owner already runs such a proxy; it is the starting point.
- **Two copies side by side,** as for Ollama. The private copy may also read the shared models. Before ComfyUI starts, the proxy asks Ollama to release idle models, and only one ComfyUI uses the card at a time.
- **Custom nodes are programs from strangers.** They run with ComfyUI's rights. The service therefore runs as its own account, may write only to `/var/lib/comfyui`, and cannot read home folders.
- **The real case is large.** The owner's ComfyUI has more than twenty node packages, about 250 Python packages and takes 8.9 GB. It runs on Python 3.12 and PyTorch 2.13 with CUDA 13.0. The recipe is only good enough when that set of nodes loads.

**Done when:** the owner's node set loads without an import error, and one SDXL image is made from a saved workflow. Again after a reboot and after a system update, the same seed gives the same image.

## Step 5: gpu-unlock

Only after steps 2 to 4 have run for a while without trouble, so that a later fault has one suspect. RTX 30 is the series the project calls stable, and it already unlocks both of the owner's cards under Rocky Linux. What was never checked there, and is checked here, is the gain and whether results stay identical. The comparison can be made on the running system at any time, before EmberOS exists for it.

**Expected gain:** the project claims 30 to 55% faster image generation with FP16 and BF16 models, 0 to 15% for quantized Ollama models, and nothing for INT8, FP8 and INT4 models. If Ollama is the main use, this step is not worth doing.

**How it works here:**

- A recipe kept on this machine, in its own folder `/var/lib/recipe/recipes`. It is not in the public catalog and not in an EmberOS release (decision 4).
- Its module is built in step 1's way and placed beside NVIDIA's. The load script of step 2 loads it first when it is there, with `targets=all`: both cards are RTX 30 and supported. No change to the boot image or to the kernel options is needed, because nothing claims the card earlier.
- The project's own installer is not used: it knows Arch, Debian and Fedora/RHEL tools that EmberOS does not have.
- It needs NVIDIA 610.43.03 firmware, which its own scripts take out of two NVIDIA downloads on the user's machine. The pinned checksums come from its RPM recipe, because its download script checks none. This is independent of the installed driver version.

**Risks:**

- Open reports describe RTX 30 cards dropping off the bus after suspend. This machine must not suspend.
- One report lost five RTX 3090 cards behind a shared PCIe switch.
- One RTX 4080 report found rare wrong results with no error message. No such RTX 30 report was found, but this is why the check below compares results and not only speed.

**Done when:**

1. Twenty images with fixed seeds are bit-identical with the unlock on and off.
2. A long PyTorch run of repeated inputs, at least 50,000 passes, has no mismatch.
3. The measured speed gain is written down here.
4. Twenty cold boots all end with the card unlocked and working.

**Going back:** remove the recipe and power the machine off completely. A restart may not be enough.

## Step 6: the owner's machine

The owner decided on 2026-12-17 that EmberOS becomes the system of the whole machine, and that the machine is emptied and set up from nothing. Only Ollama, ComfyUI and the work of two developers come back. The other services that run there now are dropped, so EmberOS needs no recipes for them.

- The three disks get one job each: the system, the people's files and projects, and the models. Replacing the system then touches one disk.
- EmberOS 1.1 goes on one emptied disk first. The disk with the old system stays as it is until EmberOS runs well on this hardware. Steps 1 to 5 are then tried there.
- The other disks are emptied only after a checked copy exists elsewhere and the owner gives the word.
- **What EmberOS still lacks for two developers:**
  - `dev-tools` and `dev-c`, with EmberOS package lists (see step 4)
  - `backup`, whose recipe does not list EmberOS
  - the `acl` package, which sets shared rights on project folders; the kernel supports them already
- A container engine and a private network (VPN) client are needed only if the owner asks for them.

## Order and cost

- Steps 1 and 2 are the larger part, and step 4's package pins come next. Step 3 is small. Step 5 is small but needs patience on the real machine.
- Ollama does not depend on ComfyUI. If step 4 takes longer, steps 1 to 3 are already useful.
- No step needs a kernel rebuild as long as the build folder is kept.
- Only the release that carries `nvidia-compute` needs an image build. Until then, the owner's machine can install the recipe from a local file, which Recipe treats as the owner's own recipe. In that time a new EmberOS kernel needs a newer file by hand.

## Decisions

The owner accepted the recommended answers on 2026-12-16. This settles the design. It is not yet the go to start the work.

1. **Release:** the driver comes with the EmberOS release after 1.1. Version 1.1 repairs faults of 1.0 and does not wait for it. The owner's machine can use the recipe from a file before that.
2. **No release without the modules:** an EmberOS release whose kernel has no NVIDIA modules is refused, unless the owner passes the override.
3. **Access:** Ollama and ComfyUI answer only on the machine itself. Other computers reach them over SSH. No firewall port is opened.
4. **gpu-unlock stays off the public catalog** and out of EmberOS releases. It works by getting past a lock in NVIDIA's signed firmware, the project says it claims no approval to redistribute the firmware files, and a fault would look like a fault of EmberOS.
5. **The kernel build folder is kept**, with its source folder (see "What is known"). Topic 19 proposes deleting each kernel's signing key after publishing. For EmberOS that would mean a new kernel for every driver update, so topic 19 must settle this before it is built.

6. **The machine has two graphics cards** (owner, 2026-12-17). Read on the machine: an RTX 3090 and an RTX 3060. One driver runs both, and gpu-unlock covers both.
7. **EmberOS takes over the whole machine,** emptied first, for Ollama, ComfyUI and two developers with shared projects. One of them is the administrator and has private models that the other cannot see (owner, 2026-12-17).
8. **The machine runs EmberOS from the start, and no other system stands in for it** (owner, 2026-12-17). Running it there is how EmberOS is tested. EmberOS 1.1 goes on first: the installer of the published 1.0 cannot finish the default server software, which 1.1 fixes. What is missing is then added on the machine itself.

## Sources

- NVIDIA 620.73.04 documentation: [installed components](https://download.nvidia.com/XFree86/Linux-x86_64/620.73.04/README/installedcomponents.html), [GSP firmware](https://download.nvidia.com/XFree86/Linux-x86_64/620.73.04/README/gsp.html), [open modules](https://download.nvidia.com/XFree86/Linux-x86_64/620.73.04/README/kernel_open.html), [device files](https://download.nvidia.com/XFree86/Linux-x86_64/620.73.04/README/faq.html)
- [Ollama on GPUs](https://docs.ollama.com/gpu), [Ollama on Linux](https://docs.ollama.com/linux), [Ollama FAQ](https://docs.ollama.com/faq)
- [ComfyUI readme](https://github.com/Comfy-Org/ComfyUI)
- [gpu-unlock](https://github.com/zagitta/gpu-unlock), read at `7eb51bc`; issues [311](https://github.com/Zagitta/gpu-unlock/issues/311) (suspend), [260](https://github.com/Zagitta/gpu-unlock/issues/260) (PCIe switch), [397](https://github.com/Zagitta/gpu-unlock/issues/397) (wrong results), [306](https://github.com/Zagitta/gpu-unlock/issues/306) (unchecked downloads)
