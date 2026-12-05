# Identity

The reference sheet is [system.html](system.html) (screenshot: system.png). This file records the decisions and the reasons behind them.

## Strategy statement
OpenCult's identity is one bit: black ink, white paper, square dots. It is plain and honest like the promise, cheeky like the name, and native to the terminal where its users live. It deliberately looks nothing like the near-black, one-accent, Inter developer-tool kit (see competitors.md).

## The mark
- **What**: a halftone skull on a square grid. The light falls on the crown, so the dots thin out there and gather around the eyes, the cheekbones and the jaw. It has a solid outline and a grin with six square teeth.
- **Origin**: the founder picked the pixel-halftone skull from a generated exploration (2026-12-05). The final mark is redrawn from scratch as geometry in `tools/skull_draw.py`, which defines the skull outline, eye sockets, nose, mouth and teeth as shapes and does not read the reference image. Run `python3 tools/skull_draw.py out.json` to regenerate it.
- **Variants** (assets/logo/):
  - `skull-halftone.svg`: 48-column halftone, for 160px and up.
  - `skull-halftone-small.svg`: 36 columns, for 96–160px.
  - `skull-solid-16.svg`: drawn pixel by pixel on 16×16, for anything under 96px (favicon, avatar, inline).
  - `skull-bone.svg`: light bone with holes for the features, for dark backgrounds (the halftone inverts badly on dark).
  - `../skull-terminal.txt`: the bone skull in half-block characters, for the CLI.
- **Rules**: never stretch it; no gradients, shadows or outlines; keep at least 1 skull-width of empty space around it; don't redraw the dots by hand (regenerate instead); no crossbones.

## Files
- **Lockups**: `assets/logo/lockup.svg` and `lockup-white.svg`, the solid skull plus wordmark on one 76×16 pixel grid. The wordmark is outlined from Departure Mono glyphs, so it doesn't need the font installed.
- **Wordmark alone**: `wordmark.svg` and `wordmark-white.svg`.
- **Icons**: `favicon.svg` (switches to white in dark mode), `favicon.ico` (exact 16, 32 and 48 px), `apple-touch-icon.png` (180), `icon-192.png`, `icon-512.png`.
- **GitHub**: `avatar.png` (500×500, for the org); `assets/social-card.png` (1280×640, for the repo's social preview and og:image; source: `social-card.html`).
- **CLI**: the bare `opencult` command and `opencult --help` print `crates/opencult/src/skull.txt`.
- **Ink rule**: the brand uses pure #000 on purpose (it's a one-bit system). Linters that flag pure black can ignore it here.

## Wordmark
`opencult` in lowercase, set in Departure Mono, sitting to the right of the solid skull. The gap between them equals the width of the skull's eye. In running text the name is written OpenCult.

## Type
- **Departure Mono** (Helena Zhang, SIL OFL 1.1): wordmark, headings, labels, commands, data.
- **Public Sans** (USWDS, SIL OFL 1.1 plus CC0 for the government's changes): body text, descriptions, docs.
- Font files and their licenses live in assets/fonts/.

## Colour
Ink #000000, paper #FFFFFF, grey #6B6B6B (5.3:1 on white, for secondary text only). There is no accent colour; on dark surfaces, swap ink and paper.

## Status vocabulary
Status is drawn with the same squares, so it works without colour:
- solid square: Checked
- hatched square: Not reviewed yet
- dotted square: keeps data for a set time

Every listing shows its review status. The "keeps" line appears only once someone has actually checked it.

## Open
- Juice's terms on ownership of generated output: not found (checked 2026-12-05). The final mark doesn't use the generated image, but confirm this before registering a trademark.
