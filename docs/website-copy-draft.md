# New website copy

Approved by the owner on 14 December 2026 ("Yes, build the pages"). The pictures of section 13 are still to be made.

How to read it: headings and plain paragraphs are the words a visitor sees. Grey blocks (`>`) are notes for us and never appear on a page.

**Every page answers three questions, in this order:** What do I get? What does that look like when I use it? Is it for me?

**The four promises**

| System | For | Promise |
|---|---|---|
| LevitateOS | People who use Linux every day and work with a coding agent | Let your agent change your system, and keep the one that works |
| EmberOS | People who look after their own servers | Change a server without betting it on the change |
| AcornOCI | People who want an agent to work somewhere other than on their own system | Give your agent a computer of its own |
| AcornOS | People who want to understand the whole machine | A desktop small enough to get to know |

**Words we use:** "two root partitions, A and B", "the root you're running", "the other root". Not "two copies of the system" (changed 23 December 2026): only the root filesystem exists twice, your files and settings are shared. The root you came from holds the previous system until you run `recab copy`; it isn't a permanent spare.

**The story under all of it** (the owner, 15 December 2026): Recipe exists because waiting for a maintainer to package an update takes too long. The OS exists so that Recipe could. The two roots exist because an AI agent does the root work on this computer, and it will get something wrong one day. Text about the two roots says that first and the mechanism second. See `docs/product-handoff.md` §1a, and section 14 for the new wording.

---

# 1. LevitateOS home (`/`)

> Page title: LevitateOS: let your agent change your system
> Search description: A Linux desktop with two root partitions. Changes go into the one you aren't running, so the one that works is still there.
> Footer line: Change anything. Keep what works.

## Let your agent change your system. Keep the one that works.

LevitateOS is a Linux desktop with two root partitions, A and B. You run one, and changes go into the other. If the changed root won't start, you still have the one you were using.

**Download the 1.0 preview** · See how a change works

1.0 is an early preview, tested in virtual machines so far.

> Picture: the real LevitateOS desktop, large, with a terminal open where an agent is working. Today's hero has no product in it.

## Make the change you've been putting off

Swap the desktop. Add a driver. Ask Claude Code to rework the whole setup. You keep working while it happens, because none of it touches the root you're running.

1. **Make the change.** You do it, or your agent does. It goes into the other root.
2. **See what changed.** Compare the two roots before you restart.
3. **Restart into it.** If you like it, carry on from there.
4. **Or go back.** If it crashes while starting, the computer returns to the old root. If it freezes, restart it yourself. If it works but you don't like it, switch back: the old system stays there until the new one is copied over it.

Your documents are shared by both roots. This protects your system, so keep backing up your files.

> Picture: the Recab app with both roots side by side (the screenshot we have).
> Link: How the two roots work (docs, A/B roots)

## The program you want isn't there? Ask your agent.

Point Claude Code, Codex or OpenCode at a folder and name the program you want. Your agent writes a short recipe, you read it, and Recipe builds and installs it.

While it's being built, it can't see your home folder. Don't want it any more? Remove it, and its files go too.

> Link: What Recipe can do
> Picture: an agent in a terminal next to the finished recipe in the Recipe app. New screenshot.

## A desktop you already know

You get KDE Plasma, Firefox, sound, Wi-Fi and printing, set up while you install. Most programs made for Linux run as they come.

Every part of the desktop can be removed like any other program, so you can strip it down or replace it.

> Picture: the desktop in daily use, with Firefox and the file manager open. New screenshot.

## Find out what's filling your disk

Open Recdirstat to see your biggest folders at a glance. It also shows what a change added to the other root, before you restart into it.

## Install it with the guide beside you

The guide is on one side of the screen and a terminal is on the other. Let the helpers take you through it, or type the commands yourself and see what each one does.

## Is it for you?

**Yes, if** you're at home on Linux, you work with a coding agent or want to start, and you have a spare computer or a virtual machine to try it on.

**Not yet, if** it would be your only computer. 1.0 is our first preview, and we haven't tested it on real hardware.

**Good to know**

- It needs a 64-bit Intel or AMD computer with 8 GB of memory and 32 GB of disk.
- It's an independent system, built from signed Fedora packages with its own kernel, installer and package manager.
- It sends us no usage data.

**Download the 1.0 preview** · Compare our four systems

---

# 2. EmberOS home (`/ember/`)

> Page title: EmberOS: change a server without betting it on the change
> Search description: A Linux server with two root partitions. Changes go into the one that isn't running. Coming soon.
> Footer line: Change the server. Keep the one that runs.

## Update your server. Keep the one that works.

EmberOS is a Linux server with two root partitions, A and B. Your services keep running on one while changes go into the other. You choose when to restart into it.

**Coming soon** · Read the docs

> Picture: a small server in a real place, such as a shelf at home or an office cupboard, with one red light. Clearly lighter than today's set, which is almost black.

## Change it on Tuesday. Restart on Sunday.

Install, update and rearrange while people are using the server. The running root isn't touched, so the only interruption is the restart, at a time you pick.

If the new root crashes while starting, the server goes back to the old one by itself. If it freezes, restart it and the old one comes up.

## Look after it from your browser

Open the web console to see your services, logs, disks, network and firewall. Install software there, compare the two roots, or open a terminal.

Prefer SSH? Everything in the console is also a command. That also makes it easy to let your agent help.

> Picture: the services page of the console (the screenshot we have).

## Nothing running that you didn't ask for

There's no desktop and no login screen to keep up to date. The web console starts when you open it and stops when you leave.

## Missing a tool? Ask your agent.

Your agent writes a short recipe, you read it, and Recipe installs the tool. When you remove it, its files go too.

> Link: What Recipe can do

## Is it for you?

**Yes, if** you look after your own server, at home or at work, and a bad update has ever cost you an evening.

**Not if** you want a screen and a mouse on it. LevitateOS and AcornOS are our desktops.

**Good to know**

- There's no release to download yet. You can build it from the source.
- It will need a 64-bit Intel or AMD machine with 4 GB of memory and 32 GB of disk.
- It's an independent system, built from signed Rocky Linux packages with its own kernel, installer and package manager.
- It sends us no usage data.

---

# 3. AcornOCI home (`/acornoci/`)

> Page title: AcornOCI: give your agent a computer of its own
> Search description: A small, complete Linux system in a container. Put your coding agent in it and let it work away from your own system. Coming soon.
> Footer line: A computer of its own, for your agent.

## Give your agent a computer of its own.

AcornOCI is a small, complete Linux system in a container. Put your coding agent in it and let it install, try and break things there. It only sees the folders you share.

**Coming soon** · Read the docs

> Picture: a laptop with one terminal window open, the agent's small world on a normal desk. The idea is "small, separate, yours". No jars, trays or wax seals.

## Your agent, ready in two commands

Claude Code, Codex and OpenCode are in the catalogue. Start the container, install the one you use, and run it. You don't need administrator rights.

```
podman run -it -u acorn -v acorn-home:/var/home/acorn acornoci:1.1 sh -l
recipe install codex
codex
```

Its home folder is kept, so your agent and its settings are still there in the next container.

> Checked on 14 December 2026 with rootless Podman: all three agents install and start (we ran `--version`; nobody has signed in and done work with one yet). A second container with the same home still had Codex.
> "Two commands" counts starting and installing; the third line uses it.

## Broke it? Throw it away.

Delete the container and its home, and start again in seconds. Apart from the folders you shared, nothing on your own computer has changed.

## Tools in seconds

Need `jq`, `ripgrep` or `bat`? One command installs a tool, and one removes it. The catalogue is already in the image.

> Link: What Recipe can do

## Make it your team's

Put your tools and scripts on top, give the image a name, and everyone starts from the same one.

```
FROM acornoci:1.1
COPY report.sh /usr/local/bin/report.sh
```

## Is it for you?

**Yes, if** you use Podman and want a clean place for an agent, a script or an experiment.

**Not yet, if** your agent has to compile programs through Recipe. Recipes that build from source don't work in the container yet.

**Good to know**

- The image is 125 MB.
- There's no release to download yet. You can build it from the source.
- It runs in Podman. We haven't tried Docker yet.
- Programs that need glibc won't run, because the system is built on musl.
- It's an independent system, built from Alpine Linux packages.

> When recmcp is released it belongs high on this page: your agent works in the container from outside, and you see what it does. No promise on the page until it is out.

---

# 4. AcornOS home (`/acorn/`)

> Page title: AcornOS: a Linux desktop small enough to get to know
> Search description: A light Linux desktop made of few, simple parts. It has two root partitions, so you can change it and go back.
> Footer line: Small enough to get to know.

## A desktop small enough to get to know.

AcornOS is a light Linux desktop made of few, simple parts. Look inside, change what you like, and keep the system that works while you learn.

**Download the 1.0 preview** · Read the docs

1.0 is an early preview, tested in virtual machines so far.

> Picture: the real AcornOS desktop on a modest laptop, warm light. The oak and acorn colours stay.

## Less to learn, less in the way

Services start from short scripts you can open and read. The everyday commands come from one small program, BusyBox. When something isn't right, there are fewer places to look.

## Everything you need to get going

The light LXQt desktop, Firefox, Wi-Fi, sound and printing are set up while you install. Don't need one of them? Remove it like any other program.

> Picture: the AcornOS desktop in daily use. New screenshot.

## Learn by changing things

AcornOS has two root partitions, A and B. You run one, and changes go into the other. If the changed root crashes while starting, the computer goes back to the old one. If it freezes, restart it.

So try the thing you aren't sure about, or let your agent try it. Your documents are shared by both roots, so keep backing those up.

> Picture: the Recab app on AcornOS (the screenshot we have).

## Bring your agent

Claude Code, Codex and OpenCode are in the catalogue for AcornOS. Ask one for a program that's missing: it writes a short recipe, you read it, and Recipe installs it.

> Link: What Recipe can do

## AcornOS or LevitateOS?

**Choose AcornOS if** you like a small system and want to know how it works.

**Choose LevitateOS if** you want the widest choice of programs. Some programs, such as Steam, are made for a different C library (glibc) and don't run on AcornOS.

**Good to know**

- 1.0 is our first preview. Try it on a spare computer or in a virtual machine.
- It needs a 64-bit Intel or AMD computer with 8 GB of memory and 32 GB of disk.
- The desktop is in English only, and Bluetooth audio doesn't work yet.
- It's an independent system, built from Alpine Linux packages with its own kernel, installer and package manager.
- It sends us no usage data.

**Download the 1.0 preview** · Compare our four systems

---

# 5. Recipe (`/recipe/`, the same text on all four systems)

> Page title: Recipe: when a program isn't packaged, your agent can do it
> Search description: A package manager for you and your coding agent. Your agent writes a short recipe, you read it, and Recipe builds and installs the program.

## Not packaged? Your agent can fix that.

Recipe is a package manager for you and your coding agent. Name the program you want. Your agent writes a short recipe, you read it, and Recipe builds and installs it.

**Get Recipe for your Linux** · Read the docs

It's already in all our systems.

> Picture: an agent in a terminal on the left, the recipe it wrote on the right. New screenshot.

## From "I want that" to installed

1. **Ask.** Give your own agent a folder and the name of a program. Claude Code, Codex, OpenCode: use whichever you like.
2. **Read.** A recipe says where the program comes from, what gets installed and what the build may use. Most fit on a screen or two.
3. **Install.** Recipe downloads the program, checks it's the right file, builds it and puts it in place.

## Here's what a recipe looks like

> Keep the shortened ripgrep example. Replace the four line-by-line notes with these three:

- **Where it comes from.** The exact download, with a checksum. A different file is refused.
- **What you get.** Every file it installs, and where it goes.
- **What it may use.** Network, memory and time, with limits.

## A build can't wander through your files

Building a program means running someone else's scripts. Recipe runs them behind a wall, away from your home folder. They get the files, network ports, memory and time the recipe lists, and you see that list before you start.

The wall protects you while a program is being built. Once it's installed, it runs with your rights like any other program, so install what you trust.

The wall is Ginux, created and led by Greg Kurtzer. It's a young project, and it isn't a virtual machine.

> Link: What the wall does and doesn't do (docs). The host/wall/domain drawing, execution modes and grant details move there.

## Your disk stays yours

Downloads and build files are deleted once the program is installed. When you remove a program, its files go too. The Storage page shows what's left and how big it is.

## Nothing changes behind your back

Recipe looks for new versions when you ask, and updates one program at a time. If there's a newer version without a recipe, let your agent update the recipe.

## Just for you, or for everyone

Programs you install for yourself go in your home folder, work at once and leave the system alone. On LevitateOS, EmberOS and AcornOS, programs for everyone go into the root you aren't running, and are there after a restart.

## Share your recipes

Keep your recipes in a folder or a Git repository. Add a friend's or your team's, and install from it the same way.

## Try it on the Linux you have

```
curl -fsSL https://levitateos.org/recipe/install.sh | sh
```

There are packages for Fedora, Debian, Ubuntu and Alpine, and an archive for Arch and other 64-bit Intel or AMD systems. You need Linux 6.10 or newer. The first program you build from source also downloads a 330 MB set of compilers, once.

Want to see the script before you run it? Here's how.

> Keep the manual packages in a fold-out, or move them to the docs.

## Good to know

- Some recipes install software that isn't open source. The Recipe app tells you before you install it.
- A recipe says which systems it works on, and Recipe checks that before it downloads anything.
- Building a program needs an account that can use `sudo`. Most ready-made programs install from any account.
- In AcornOCI, Recipe installs ready-made programs. Recipes that build from source don't work there yet.
- There's no AI inside Recipe. You use your own agent, or none at all.

---

# 6. Download LevitateOS (`/download/`)

## Try LevitateOS 1.0

A first preview, released on 18 November 2026. Put it on a spare computer or in a virtual machine.

**Download the ISO (1.6 GiB)** · Release notes · Check your download

## Before you install

> Short, and above the steps. Full details stay in the release notes.

- **Installing erases the disk you choose.** Back up first. Check the device names carefully in the boot step: the 1.0 installer erases the partition you name as root B without checking it.
- **We've only tested it in virtual machines.** Wi-Fi, graphics, sleep and sound on real laptops are unknown.
- **With A/B roots, 1.0 doesn't save settings as you'd expect.** That includes Wi-Fi networks, passwords, users and printers. There's a workaround, or you can choose a single root when you install.
- **Anyone can sign in as a guest without a password** until you turn that off.
- **There's no disk encryption yet,** and the processor's security updates aren't loaded.
- **Unplug USB drives you don't know** before you take the installer online. One could let someone else sign in to it.

> Links: the workaround, turning off the guest login, all known limits (release notes).
> 1.1 is meant to fix the settings, guest, encryption, processor and USB items. Remove each line when 1.1 is out and that fix has been seen working.

## What you need

A 64-bit Intel or AMD computer with 8 GB of memory, 32 GB of disk, UEFI with Secure Boot turned off, and an internet connection.

## Four steps

1. **Put it on a USB drive.** This erases the drive. How to do it on Linux, macOS and Windows.
2. **Start from the USB drive.** The guide opens next to a terminal.
3. **Go online.** The desktop and your first programs are about 750 MiB. You can also download them beforehand.
4. **Follow the guide.** It takes you from an empty disk to your new desktop.

## Check your download

Run this in your downloads folder. It should answer `OK`.

> Keep the SHA-512 command. Put the signature check in a fold-out called "Check that it really came from us".

---

# 7. Download AcornOS (`/acorn/download/`)

> Same page as LevitateOS, with these differences.

## Try AcornOS 1.0

A first preview, released on 18 November 2026. Put it on a spare computer or in a virtual machine.

**Download the ISO (1.3 GiB)** · Release notes · Check your download

Extra lines under "Before you install":

- **Some programs won't run,** such as Steam. They're made for a different C library (glibc).
- **The desktop is in English only,** and Bluetooth audio doesn't work yet.

---

# 8. Download EmberOS (`/ember/download/`)

## EmberOS is coming soon

There's no release to download yet. If you can't wait, you can build it from the source.

**Build it yourself** · Follow the project on GitHub

## What you'll need

A 64-bit Intel or AMD machine with 4 GB of memory, 32 GB of disk, and UEFI with Secure Boot turned off.

## What installing will be like

You start the server from a USB drive, with a guide next to a terminal. It sets up the two roots and your first account. After that you can unplug the screen and use SSH or the web console.

---

# 9. Download AcornOCI (`/acornoci/download/`)

## AcornOCI is coming soon

There's no ready-made image yet. You can build it from the source and run it in Podman today.

**Build it yourself** · Read the docs

## Build it, load it, start it

```
cargo xtask build container acorn
cd .artifacts/prepared/acorn/container
podman pull oci-archive:acornoci.oci.tar
podman tag IMAGE_ID acornoci:1.1
podman run --rm -it acornoci:1.1
```

`IMAGE_ID` is the number the `pull` command prints. The image is 125 MB, and building it needs a good deal more disk space. The docs tell you how to get the source and what you need.

> The Docker commands, the digest and the layer details move to the docs. The Docker commands return here once someone has run them.

---

# 10. Compare the systems (`/systems/`)

> Page title: Which of our four systems is for you?

## Which one is for you?

**I want a desktop for every day.** LevitateOS has KDE Plasma and runs most programs made for Linux.

**I want to look after a server.** EmberOS has no desktop, and a web console when you need one. Coming soon.

**I want a place for my agent to work.** AcornOCI runs in a container on the computer you already have. Coming soon.

**I want a small desktop I can understand.** AcornOS has LXQt and fewer, simpler parts.

## What you get with all of them

- **Your agent can add what's missing.** It writes a recipe, you read it, and Recipe installs the program.
- **You can see what happens.** Recipes are short, and the source of all four systems is public.
- **No usage data.** The privacy page lists the few connections a system makes by itself.

On LevitateOS, EmberOS and AcornOS you also get two root partitions, so there's a system to go back to.

## Side by side

> One table, here only. It leaves all four home pages. Rows: Good for, What you see, Runs programs made for glibc (yes, yes, no, no), A/B roots, Memory, Download size, Status.
> The technical rows (C library, init, kernel, admin tool) sit in a fold-out called "Technical details".

## Built on the work of others

Our systems are independent, and their packages come from Fedora (LevitateOS), Rocky Linux (EmberOS) and Alpine Linux (AcornOCI and AcornOS). Recipe's wall is Greg Kurtzer's Ginux. We also learned a lot from Arch, Nix, Gentoo and Universal Blue. Thank you.

---

# 11. Small texts on every page

| Place | New text |
|---|---|
| Links to the other systems, at the bottom of each home page | LevitateOS: a desktop for every day. EmberOS: a server you can change safely. AcornOCI: a computer for your agent. AcornOS: a small desktop you can get to know. |
| Under screenshots with sample data | Screenshot with sample data. |
| Page not found | This page isn't here. It may have moved, or there's a typo in the link. |
| AcornOCI's label in the top bar | Container (no change) |

---

# 12. What moves and what stays

**Moves to the docs:** the numbered A/B rules and timings, the installer commands, the host/wall/domain drawing, execution modes, grant details, the manual Recipe packages, AcornOCI's digest, layers and test results.

**Moves to the release notes:** the long repair procedures now on the two download pages.

**Stays as it is:** the docs, release notes, licences, privacy and update-channel pages. People go there for exact facts. All page addresses stay too.

**Disappears:** sentences that only deny something nobody asked about ("there is no install hub"), the comparison table on every home page, and the text shared word for word by three home pages.

# 13. Pictures

The pictures come after the words are approved. The plan:

1. **Show the product first.** Each home page opens with the real system on a screen. EmberOS shows its console.
2. **One photo per page that shows where you'd use it:** a desk, a shelf with a small server, a laptop on a kitchen table.
3. **No symbols for our internals:** kilns for two roots, trays for layers, wax seals for checksums.
4. **Each system keeps its colours:** green, red, brown and sand. EmberOS becomes much lighter.

That means about 9 new screenshots and 8 to 10 photos, replacing the 24 we have.

---

# 14. Why there are two roots (live since 15 December 2026)

> Replaces the words of the LevitateOS section "Make the change you've been putting off". The steps and the picture stay.

## Your agent runs the computer. You can go back.

On LevitateOS you can hand the whole job to an AI agent: installing, updating, configuring, as administrator. One day it will get something wrong.

That's why the system has two root partitions, A and B. Your agent works on the one you aren't running. If it makes a mess of it, you go back to the one that worked. If it's good, you keep it, and the old system stays there until the new one is copied over it.

Your documents and settings are shared by both roots. This protects your system, so keep backing up your files.

> Recipe page, in place of "Nothing changes behind your back":

## Don't wait for someone else to package it

A new version is out, but your system doesn't have it yet. Usually you wait until a maintainer packages it. Here, your agent updates the recipe and you install the new version today.

We wanted that for ourselves. It's why we made Recipe, and then an operating system around it.

> AcornOS home, first paragraph of "Learn by changing things":

Let your agent look after AcornOS, or change things yourself. Either way something will break one day. So the system has two root partitions: changes go into the one you aren't running, and you can go back to the one that worked.

> EmberOS home, extra first paragraph of "Change it on Tuesday. Restart on Sunday.":

An agent can do your server's admin work, and agents make mistakes. So it works in the other root while the one you're running keeps serving.

> Docs, first lines of the recab guide, before the two roots:

recab is there because an AI agent may be running your computer as root. It changes the root you aren't running, so a mistake there leaves you a working root to go back to.

---

# 15. The home pages from the premise (approved 15 December 2026)

Sections 1, 2, 4 and the home page parts of section 14 are replaced. The owner's verdict on the earlier copy was that it missed the point: these systems are built to be run, maintained and administered by your AI (`docs/product-handoff.md` §1a). The words of the three home pages are in `docs/website`: `src/lib/variants.ts` (headlines, leads, descriptions) and `src/components/pages/{Levitate,Ember,Acorn}HomePage.astro`.

The order on each page: what your AI does for you; things you could ask it; why not on the Linux you have (the other root, compare, go back, Recipe); bring your own AI; you're still the owner.

Still written from the old idea: the comparison, download and Recipe pages, the docs introductions, and the photographs, which show objects and no AI at work.

---

# 16. Two-pillar copy angle: Recipe + A/B roots (approved 21 December 2026)

Replaces section 15 and updates all website marketing pages (`src/lib/variants.ts`, `src/lib/editions.ts`, `LevitateHomePage.astro`, `EmberHomePage.astro`, `AcornHomePage.astro`, `AcornociHomePage.astro`, `RecipePage.astro`, `SystemsPage.astro`, and `DownloadPage.astro`).

**The two pillars:**
1. **Recipe:** the package manager where your AI is the maintainer (no waiting on distro maintainers; your AI writes/updates the recipe, you read it, Recipe builds and installs it).
2. **A/B roots (`recab`):** booted root is locked, other root is unlocked—so your AI can break things safely, and you boot back to the working root. On AcornOCI, disposability replaces A/B: throw the container away and start a fresh one.

**Tone and terminology:**
- Dry and understated: calm, matter-of-fact, minimal adjectives.
- Name **Recipe** and **A/B** (`A/B roots`, `booted root is locked, other root is unlocked`) directly; introduce `recab` when naming the tool.
- Drop the "Stop being your own system administrator" / chat-prompt list (`Asks`) sections. Open directly into Pillar 1 (Recipe) and Pillar 2 (A/B roots), followed by Bring your own agent (or do it yourself), the OS itself, A/B limits (`/etc` and home folders are shared), and Is it for you?

**Tailored heroes:**
- **LevitateOS:** "Your AI is the package maintainer. / A/B roots are the safety net."
- **EmberOS:** "Let your AI maintain the server. / A/B roots keep it running."
- **AcornOS:** "A minimal desktop for your AI. / A/B roots for when it breaks."
- **AcornOCI:** "A disposable Linux container. / Recipe inside, nothing at risk."
- **Recipe:** "The package manager where / your AI is the maintainer."
