# Glint development plan

Glint is its own app (no ArtCraft code), Rust, for Linux, Mac and Windows, in the Sedge look.

## Phase 0 and 1: setup and library — done (0.1.0)
Workspace, shared kit, catalog, import, thumbnails, grid, viewer, ratings, flags, labels, albums, search.

## Phase 2: Develop — done (0.2.0)
Edit stack per photo (SQLite), pipeline in glint-core/develop.rs, sliders, HSL mixer, histogram, crop/straighten/turn/mirror, before/split/after, undo, presets, copy/paste, edited thumbnails. Not yet: tone curve, clarity, lens/profile corrections. While a slider is dragged the picture draws at half size.

## Phase 3: RAW and HEIC — done (0.3.0)
craft-raw (MIT/Apache, reads the files) plus our own develop step (black level, white balance, demosaic, camera colour from DNG tags or LightCraft's camera tables) for RAW, heic-decoder (pure Rust, MIT/Apache) for HEIC. Browsing uses the embedded JPEG; Develop uses the developed RAW (cached at 2600 px in cache/raw). Tested on 203 CR2 files and iPhone HEICs. Not yet: per-camera color profiles/lens corrections, RAW white balance and highlight recovery beyond the Develop sliders, HEIC from non-iPhone cameras, HDR gain maps.

## 2b (part): tone curve and clarity — done (0.7.0)

Still open from 2b: history list, paste-chooser.

## Phase 6: Assistant — done (0.6.0)

glint-core/assistant.rs (services, keys, tools, approval, Ollama pull) and app/assistant_ui.rs. Tools: list_photos, look_at_photos, propose_changes (rating, flag, label, album, edit). Not done: subject/sky masks, assistant-built local masks.

## Phase 5: Output — done (0.5.0)

Export dialog, batch export, resize, sharpen, watermark, contact sheets. EXIF copy and WebP lossy are not done.

## Phase 4: Local edits — done (0.4.0)
glint-core/local.rs: brush (painted into a small soft raster), linear and radial masks, each with ten adjustments; spot removal (heal matches the ring around the patch, or clone). Positions are fractions of the finished picture, so set the crop first. Spots run before the look, masks after. Copying settings leaves the target photo's own spots and brush masks alone and brings gradients. Not yet: masks that follow a crop change, range masks (by colour or brightness), subject/sky detection (comes with the assistant), local sharpening/noise, clarity.

## Next
- 1b: watch folders for new files; mark missing files; drag photos onto albums; 100% zoom in the viewer; small stars and flags in the filmstrip.
- 2b: tone curve, clarity, a history list, paste to many in the grid with a chooser.
- 5 Output: export (JPEG, PNG, WebP, TIFF) with resize, output sharpening, watermark; batch export; contact sheets.
- 6 Assistant: shared Sedge assistant (cloud services and local models) for culling, tags and plain-words edits.
- 7 Release: .deb, Windows installer, Mac DMG, Grove Discover entry, website card, final icon.

## Decisions
- RAW: switched from LGPL `rawler` to permissive `craft-raw` on 2026-12-17, so every dependency is MIT/Apache. Cameras missing from the colour tables look muted (a Rebel T7 borrows the 200D row).
