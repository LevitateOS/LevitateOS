# reclogin: the background photographs

The login page of both systems and the LevitateOS lock screen show one of three
photographs, chosen at random every time the screen appears (decided by the
owner on 2026-12-14). The files are in `tools/reclogin/assets/<os>/backgrounds/`
and are listed in that OS's `brand.json` under `backgrounds`.

All six were made on 2026-12-14 with the model `gpt-image-2.6-sunburst` (OpenAI
images API, `size` 2560x1440, `quality` high, one image per prompt), from the
script `gen.py` kept with the owner's picks. Each prompt is its subject
sentence followed by the common look text and the palette sentence below. The
owner chose these six out of the generated sets; they are not cropped or
replaced.

Common look text (after the subject sentence):

> Fine-art landscape photograph, real camera, 35mm film look with subtle grain,
> natural light only, quiet and still, muted colours, believable physical
> detail. Wide 16:9. This is the backdrop of a computer login screen: white
> text will cover the left and the middle, so the left three quarters must be
> very dark, smooth and nearly empty, low contrast, no bright spots, no bright
> sky; the one subject sits small in the far right fifth of the frame. No text,
> no letters, no logo, no border, no frame, no people, no vignette edges.

Palette sentence, LevitateOS: "Palette: near-black green, deep moss, cold dusk
teal, one faint warm light. Flat Dutch polder country after sunset."
AcornOS: "Palette: near-black brown, umber, dark amber, a little moss green. Old
oak forest in late autumn at nightfall."

## LevitateOS (`assets/levitateos/backgrounds/`)

| File | Subject sentence |
|---|---|
| `tree.png` (L1-tree) | A single young tree hovers a hand's breadth above a misty polder meadow at the far right, its bare roots hanging free and still beaded with dew, its faint reflection in a still dark ditch below. Thick low mist dissolves the horizon into darkness across the rest of the picture. |
| `balloon.png` (L2-balloon) | Far away at the far right a hot-air balloon whose envelope is woven from overlapping dark green leaves hangs silently just above a dark field of closed tulips, its burner a tiny warm ember glow. Long rows of tulips vanish into night mist. |
| `greenhouse.png` (L3-greenhouse) | At the far right a small old glass greenhouse floats just above the dark grass, a few roots trailing beneath it, one dim warm lantern inside among plants, its glow barely touching the mist. The rest is a black-green night meadow under fog. |

## AcornOS (`assets/acornos/backgrounds/`)

| File | Subject sentence |
|---|---|
| `sprout.png` (A1-sprout) | Close to the ground at the far right an acorn has split open on dark moss and grown one thin stem with two small oak leaves, touched by the last warm light. Behind it the forest falls away into soft out-of-focus darkness and faint trunks. |
| `squirrel.png` (A2-squirrel) | At the far right a red squirrel sleeps curled in a round hollow of a huge old oak trunk, tail wrapped over its nose, lit by a very faint warm light. The rest of the picture is the dark forest behind, trunks fading into night mist. |
| `window.png` (A3-window) | At the far right, low in the roots of a giant oak, a tiny round wooden window glows faintly warm from inside, wet fallen leaves in front of it catching a little of the light. Everything else is dark forest, trunks fading into night mist. |

## What was done to the files

Every file is 2560x1440, 8-bit sRGB PNG with all metadata stripped. The
generated files (3.5 to 4.8 MB) were brought under 2.5 MB by a light Gaussian
blur (sigma 0.6 to 0.75 pixels, which only takes the film grain's top off),
with maximum PNG compression; checked enlarged and brightened five times, no
banding shows in the dark areas.

Small text must stay readable on every picture (the login's text is drawn at
250 to 1670 by 136 to 940 in its 1920x1080 design; the lock screen uses the
same header and field). The contrast of the dimmest text colour
(`text_muted`; the footer and header use the brighter `text_secondary`) against
the 99th-percentile brightness of the picture under each text zone was kept at
4.5:1 or better, by multiplying the picture with a soft mask: dark rectangles
blurred with sigma 54 design pixels, so no edge shows, and none of them touches
the subject at the far right. The rectangles are in 1920x1080 design units,
"f" is the brightness kept:

| File | Darkened |
|---|---|
| `tree.png` | the field zone (780,360)-(1450,680), f 0.8 |
| `balloon.png`, `greenhouse.png` | nothing (already above 4.5:1) |
| `sprout.png` | the footer band (150,885)-(1760,1010), f 0.5; the right foot of it (1480,890)-(1800,1010), f 0.55 |
| `squirrel.png` | the clock at the top right (1400,90)-(1800,280), f 0.55; the whole header (200,100)-(1750,260), f 0.85; the footer band (150,885)-(1760,1010), f 0.5 |
| `window.png` | the header (200,100)-(1750,260), f 0.6; the footer band (150,885)-(1760,1010), f 0.5; the lit leaves at the bottom right (1500,870)-(1800,1010), f 0.4 |

The mask was applied with ImageMagick (`-compose Multiply`, in 16-bit) before
the blur and the export.

## How they are used

- The greeter (`tools/reclogin`) picks one name from `backgrounds` at random
  when it starts (`getrandom`), so every return to the login page picks anew;
  all screens of that run show the same one. `--render-png ... --background
  NAME` draws a chosen one (the first by default).
- The LevitateOS lock screen (`recipes/lockscreen.rhai`) uses the Plasma
  slideshow wallpaper plugin over `/usr/share/reclogin/backgrounds` in random
  order with a very long interval, so it shows one of the three per lock and
  stays on it while locked. AcornOS's lock screen is XScreenSaver (a blank
  screen and a password window) and does not show the photograph.
