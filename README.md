# Glint

Sort, fix and finish your photos. A photo library and editor for Windows, Mac and Linux, part of
the Sedge family of apps by webhookstudios.

Your originals are never changed. Glint keeps its own list of your photos, with ratings, picks,
color labels, albums and every edit, in a small catalog file. Edits are settings, not new files,
so you can always go back. By default the first change to a photo goes onto a virtual copy, so the
original entry stays as it was (turn off with **Edit a copy** in the main menu).

## What works today (0.35)

### Library

- **Watch folders:** new photos that appear in a folder you watch are brought in while Glint is open
- **Missing files** (moved or deleted outside Glint) are marked, listed in the sidebar, can be pointed at their new place with **Locate…** (a whole moved folder at once), or removed from the library
- Bring in a folder (or single photos); drop folders onto the window, or pass them on the
  command line: `glint ~/Pictures/Trip`
- Photos sorted by date with month headings, plus views by year, folder, album and last import
- Fast search by name, camera, lens or folder
- 1–5 stars, pick and reject, five color labels; filter by any of them
- Albums, with Add to album from the right-click menu
- **Stacks:** group a burst or a few tries at one shot under a single thumbnail (Ctrl+G), or let
  **Stack bursts** find shots taken within 2 seconds of each other
- **Virtual copies:** another version of a photo (black and white, a different crop) without a
  second file (Ctrl+')
- **Compare:** select two to four photos and press C to see them side by side, zoomed and moved
  together, then **Keep only this** to pick one and reject the rest
- **People:** group photos by who is in them. Download the two small face models once (39 MB, they run on your computer), press Look for faces in the sidebar, then name the groups. Click a person to see their photos, right-click to join two groups (or Ctrl+click several and join them), or to hide one. Faces and names stay in your catalog
- **Map:** press M (or the pin button above the grid) to see the shown photos that carry a place as pins on a built-in world map. It works offline: nothing is loaded from the internet. Click a pin for its photos, double-click one to open it
- **Survey:** press N to see up to 24 selected photos whole on one screen, and rate or pick them there
- A single-photo view with arrow-key browsing, and a details panel (camera, lens, exposure, size)
- JPEG, PNG, WebP, TIFF, BMP, GIF, **HEIC** (phone photos) and **camera RAW** (CR2, NEF, ARW, DNG,
  RAF and many more). RAW files browse with the camera's own JPEG for speed; editing develops the
  real RAW data (about half a second the first time, then kept) with a gentle tone curve that keeps
  detail in skies and bright areas.
- Sedge themes, light and dark

### Develop (press D, or the sliders button)

- **Edit:** temperature and tint (with auto white balance and an eyedropper), exposure, contrast,
  highlights, shadows, whites, blacks, auto tone, vibrance, saturation, black and white, an
  eight-color mixer, tone curve (all colors or red, green, blue), three-way color grading,
  clarity, sharpening, noise reduction, remove halos, vignette, and a live histogram
- **Crop:** shape presets, straighten, turn and mirror, **perspective** (with auto straighten) and
  **lens fixes** (distortion and color fringing)
- **Local edits** (M): brush, linear, radial, sky, subject, brightness-range and color-range masks (Subject and Sky can use small downloadable models for much better results),
  each with its own tone and color sliders; invert, show the mask. **Spot removal** heals or clones
  round patches, with a movable source.
- **Soft proofing** (Y): see the picture through sRGB, Display P3, Adobe RGB, or a printer's .icc profile, with the colors it can't show marked in grey
- Before / split / after view, zoom and move, a clipping warning (J), and a filmstrip to jump to
  another photo
- Undo and redo, a **History** list you can click through, and named **snapshots** of a photo's
  whole look
- Presets (six built in, save your own); copy and paste settings, with a chooser for which groups
- **Sync settings** (Ctrl+Shift+S): put one photo's settings on many, and optionally even out
  brightness across them
- Undo for changes to many photos (paste, sync, reset, Assistant): Ctrl+Z in the library, or
  Ctrl+Alt+Z anywhere

### Export

- JPEG, PNG, lossless WebP or TIFF at full size, a long edge or a percent, with optional
  sharpening and a text watermark; contact sheets on Letter, A4 or square pages
- **Save as** a new copy (default), or over the original file after a yes; the old file is kept aside first
- Save in sRGB, Display P3 or Adobe RGB; the profile is stored in JPEG and PNG files
- Exported JPEG, PNG, WebP and TIFF files keep camera, lens, exposure and date; location only if you ask for it
- Runs in the background with a progress bar; files are never overwritten

### Assistant (Ctrl+J)

Ask in plain words to pick the best photo of a series, rate or label a selection, build an album,
or edit a picture ("a deeper blue sky", "brighten the subject"). It proposes changes and nothing
happens until you press Apply. Works with Claude, ChatGPT, Gemini, Kimi, any chat-completions
address, or a local model through Ollama, where nothing leaves your computer. API keys are kept in
a private file on this computer.

### Not yet

Subject and Sky masks guess more when the optional models are not downloaded, so check Show
mask. See [DEV-PLAN.md](DEV-PLAN.md), and [RELEASE-NOTES.md](RELEASE-NOTES.md) for every version.

## Build

```
cargo run -p glint --release
cargo test --workspace
glint --self-check
./install-local.sh        # build and install to ~/.local/bin
```

`GLINT_PROFILE_DIR=/some/folder` keeps the catalog, thumbnails and settings in that folder.

## Layout

- `crates/glint-core`: catalog (SQLite), import, EXIF, thumbnails, the develop pipeline, export,
  assistant. No UI.
- `crates/sedge-kit`: the shared Sedge look.
- `app/`: the window.
- `tools/render-icon`: draws the app icon.

MIT license. Third-party license texts are in `licenses/`. Reads camera RAW with `craft-raw` and uses LightCraft's camera colour tables (both MIT or Apache-2.0; see `licenses/NOTICE-camera-colour.txt`), and reads HEIC with `heic-decoder` (MIT or Apache-2.0).
