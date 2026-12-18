# Glint

Sort, fix and finish your photos. A photo library and editor for Windows, Mac and Linux, part of
the Sedge family of apps by webhookstudios.

Your originals are never changed. Glint keeps its own list of your photos, with ratings, picks,
color labels and albums, in a small catalog file.

## What works today (0.4)

- Bring in a folder (or single photos); drop folders onto the window, or pass them on the
  command line: `glint ~/Pictures/Trip`
- Library sorted by date with month headings, plus views by year, folder, album and last import
- Fast search by name, camera, lens or folder
- 1–5 stars, pick and reject, five color labels; filter by any of them
- Albums, with Add to album from the right-click menu
- A single-photo view with arrow-key browsing, and a details panel (camera, lens, exposure, size)
- JPEG, PNG, WebP, TIFF, BMP, GIF, **HEIC** (phone photos) and **camera RAW** (CR2, NEF, ARW, DNG,
  RAF and many more). RAW files browse with the camera's own JPEG for speed; editing develops the
  real RAW data (about half a second the first time, then kept) and starts from a brightened neutral look.
- Sedge themes, light and dark
- **Develop** (press D, or the sliders button): temperature, tint, exposure, contrast, highlights,
  shadows, whites, blacks, vibrance, saturation, black and white, an eight-color mixer, sharpening,
  noise reduction and vignette, with a live histogram
- Crop with shape presets, straighten, turn and mirror; before / split / after view
- Undo and redo, presets (six built in, save your own), copy and paste settings between photos
- Edits are saved with the photo in Glint and shown in the grid; originals stay untouched

- **Local edits** (press M, or the brush button): brush, linear, radial, sky, subject, brightness-range and color-range masks, each with its own
  exposure, contrast, highlights, shadows, whites, blacks, temperature, tint, vibrance and saturation; invert, show the
  mask, switch off. **Spot removal** heals or clones round patches, with a movable source.

Tone curve and export come next, see [DEV-PLAN.md](DEV-PLAN.md).

## Build

```
cargo run -p glint --release
cargo test --workspace
glint --self-check
```

`GLINT_PROFILE_DIR=/some/folder` keeps the catalog, thumbnails and settings in that folder.

## Layout

- `crates/glint-core`: catalog (SQLite), import, EXIF, thumbnails. No UI.
- `crates/sedge-kit`: the shared Sedge look.
- `app/`: the window.

MIT license. Third-party license texts are in `licenses/`. Reads camera RAW with `craft-raw` and uses LightCraft's camera colour tables (both MIT or Apache-2.0; see `licenses/NOTICE-camera-colour.txt`), and reads HEIC with `heic-decoder` (MIT or Apache-2.0).
