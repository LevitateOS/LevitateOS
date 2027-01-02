# A smaller OS update: do not download what is already there

Status: **implemented in source (2027-01-02), unbuilt.** The two-frame writer (`distro/builder`, `tools/recipe/src/target.rs`), prefix/tail verification (`tools/recipe/src/release.rs`), prefix download and `--full` resume (`tools/recupdate`), and `tail_mismatch` retry (`tools/recupdate`, `tools/recab`) are committed; live image/VM verification waits for the next release build.

## 1. In short

Every system update downloads the whole base system in one file. A large part of that file
is one thing that has not changed since 1.0: the compiler image, a small Linux with GCC,
Rust and Git, in which Recipe builds software.

**The plan:** put the image at the end of the file. A computer that has the right image
stops downloading before it. A computer that does not have it downloads the rest, as today.

| Update to | Download now | With this plan | Smaller by |
|---|---|---|---|
| EmberOS (sizes of 1.3) | 590 MB | about 258 MB | 2.3x |
| AcornOS (the 1.2 build of 20 December) | 846 MB | about 514 MB | 1.6x |
| LevitateOS (sizes of 1.3) | 963 MB | about 631 MB | 1.5x |

These are the three files of the release itself. The packages of programs that change with
it, such as the desktop, are downloaded separately and are not in this table.

- It saves about 332 MB per update: about 27 seconds at 100 Mbit/s, or 2 minutes and 13 seconds at 20 Mbit/s.
- It is **not** a 10x win, and less than the first estimate (section 5).
- An update never fails because of it. When anything about the image is in doubt, the
  computer downloads the full file.
- Older systems keep working without a change: for them it is the same one file.

**Recommendation:** build this step. Leave the larger option (section 6) for later.

## 2. What happens today

1. `recupdate` reads the signed manifest `release.json`. It names three files: the base,
   the boot files and the recipes, each with a size and a SHA-256.
2. It downloads all of `base.tar.zst` (`tools/recupdate/src/fetch.rs`, `archives`).
3. Recipe unpacks it, checks the SHA-256 on the way, and writes only the files that differ
   (`tools/recipe/src/release.rs`, `unpack_base`).

So the image is recognised as unchanged, but only **after** it has been downloaded. There is
one checksum for the whole file, so nothing can tell beforehand that a part is already there.

**Would reproducible packaging be enough? No, because it is already the same.** The image is
one ready-made file, chosen by its checksum in `tools/recipe/bootstrap/product-ci.json`.

**How often did it change? Never, in the 11 published releases.**

- The nine releases since 1.1 (AcornOS 1.1, LevitateOS 1.1 to 1.3, EmberOS 1.0 to 1.3) all
  pin the same image, `39aa16d2...ff68310`. The published ISOs of LevitateOS 1.3 and
  EmberOS 1.3 were opened: both name that image, with the same size.
- The two 1.0 releases have the same content in another wrapper. For AcornOS all 9,560 files
  inside were compared with those of today's image: no difference. For LevitateOS 1.0 only
  the size was compared.

`docs/release-engineering.md` section 7 leaves "downloading only what changed" for later; this
is a first step of it. There is also older code for downloading in segments. It saves nothing: it downloads the
full base as well, Recipe never reads the segments, and no release publishes any.

## 3. The design

**When the release is made**

1. The builder writes `base.tar.zst` in two blocks: first everything except the image, then
   the image. Together they are still one valid file with one SHA-256.
2. The manifest gets one extra entry: the size and SHA-256 of the first block, and the path,
   size and SHA-256 of the image. The signature covers it, like the rest of the manifest.

**When a computer updates**

3. `recupdate` checks the manifest's signature, as today.
4. It looks at the image on the running system and computes its SHA-256. Its name, its date
   or the installed version do not count.
5. If it is the right one, `recupdate` downloads only the first block and checks its SHA-256.
   Otherwise it downloads everything.
6. Recipe checks again, on the root it is about to change, before it writes anything: the
   first block, and the image on that root. Then it updates as today. The image file is not
   touched, and it stays recorded as part of the base.

**Where the image comes from**

- **Two roots (A/B):** `recupdate` checks the running root. `recab update` then makes the
  other root a copy of it, so the image is there too. Recipe checks that copy.
- **One root (mutable):** it is the file already on that root.

**When the image is missing, damaged or different:** the full download. If that only shows in
step 6, `recupdate` goes on downloading where it stopped, so the first block is not fetched
twice, and Recipe starts again. Nothing has been written at that point.

**Old and new programs together:** `recupdate` uses the short way only when the installed
Recipe can handle it. An older `recupdate` or Recipe ignores the new entry and uses the
whole file.

## 4. When something goes wrong

| What happens | Result |
|---|---|
| The connection drops | The download continues where it stopped, as today |
| Power cut while downloading | The same. The release counts as complete only after everything has been checked |
| Power cut while updating | As today: A/B still starts the old root; on one root the update is finished on the next try. The image is not being written, so it cannot be cut in half |
| The disk is full | The download stops with an error and the system is unchanged, as today. It needs 332 MB less room |
| Releases are skipped | No difference: the image itself is checked, not the version. 1.2 to 1.5 saves as much as 1.4 to 1.5 |
| Back to the older root | That root has its own image, which is checked again at the next update |
| A release brings a new image | Everyone downloads the full file once |
| Installing from the ISO, also offline | Nothing changes |

**Which systems:** LevitateOS, AcornOS and EmberOS, in the same way.

**The oldest release that has to work is 1.2.** Its programs ignore fields they do not know
and read the whole file (read in the source of LevitateOS 1.2 and EmberOS 1.2). From 1.2 the
first update is therefore a full download, and later ones are small. The new programs
themselves can come before the next release, as signed program updates. A computer that has
installed those saves from the next release on.

## 5. Measured and estimated

| | Figure | How we know |
|---|---|---|
| The image inside `base.tar.zst` | 331.7 of 823.5 MB | Measured in the AcornOS build of 20 December, about 1 MB accurate |
| The same in LevitateOS 1.0 | 331.3 of 929.8 MB | Measured |
| Sizes of LevitateOS 1.3 and EmberOS 1.3 | See section 1 | Read from their manifests |
| "With this plan" in section 1 | Now minus 332 MB | Calculated. For the 1.3 releases it assumes that the image takes the same room as in the two measured files |
| Seconds saved | 332 MB at that speed | Calculated, not timed |
| Checking the image, 1.29 GB on disk | A few seconds | Estimate, to be measured. On a fast connection it takes away part of the gain |
| Making two blocks instead of one | Almost no extra size | Estimate |

The earlier figure of 430 MB for AcornOS was too low. It subtracted the image at a weaker
compression (393 MB) than releases use. The base without the image is about 492 MB.

One test is still waiting for its turn on the build computer. It splits the real AcornOS file
in two and reads both forms with the libraries Recipe uses. It will give the exact size of the
first block and show whether both forms are read correctly. A small made-up file has passed
the same split, with the ordinary `tar` program only.

## 6. The larger option: only the files that changed

- **What more it gives:** for AcornOS 1.0 to 1.2 the changed files are about 165 MB, against
  492 MB for this plan's base (measured on that one pair).
- **What it costs:** a signed list of every file, a store of files or packs on the server for
  every release, and an update that puts a system together from old and new files. There are
  many more ways to end up with a wrong system, and every pair of releases needs testing.
- **Does this plan help it?** Partly. "Check what is on the disk, then leave it out" and "go
  back to the full download" stay useful. The list, the store and putting it together are new.

Recommendation: not now. It brings most of the risk, and this plan can be judged first.

## 7. The work, its risk and its tests

| Step | Where | Risk | How it is tested |
|---|---|---|---|
| 1. Write two blocks and the extra entry | `distro/builder`, `xtask` (publishing) | Low: old programs see one file | The programs of 1.2 and 1.3 read a new file and give the same system |
| 2. Update from the first block and the image on disk | Recipe | Medium: it writes the system | The same update both ways: every file and Recipe's record must be equal. Then with the image missing, cut short, one byte changed, and replaced by another |
| 3. Check the image and stop early | recupdate | Low to medium | Cut connection, power cut, full disk, a wrong image, a wrong first block |
| 4. Go on to the full file when Recipe asks for it | recab, recupdate | Medium: rare, so rarely seen | Damage the image after the download, on A/B and on one root |
| 5. Remove the unused segment code | recupdate, `distro/builder` | Low | Compiling, and the tests above |

At the end, together and only when the owner asks for a build: one update from 1.2 and one
from the newest release, on A/B and on one root, for each system, and a second update that
must be the small one.

Risk of the whole: medium while it is being built, low once step 2's comparison is equal.

## 8. What the owner decides

1. **Build this plan?** Recommendation: yes, for the next system release. Its gain is
   moderate, it returns with every update, and the full download stays as the way back.
2. **Send the new recupdate, Recipe and recab as program updates before that release?**
   Recommendation: yes. Otherwise the first small update is one release later.
3. **Also start on the larger option?** Recommendation: no.
