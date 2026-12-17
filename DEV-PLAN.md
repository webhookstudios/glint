# Glint development plan

Glint is its own app (no ArtCraft code), Rust, for Linux, Mac and Windows, in the Sedge look.

## Phase 0 and 1: setup and library — done (0.1.0)
Workspace, shared kit, catalog, import, thumbnails, grid, viewer, ratings, flags, labels, albums, search.

## Phase 2: Develop — done (0.2.0)
Edit stack per photo (SQLite), pipeline in glint-core/develop.rs, sliders, HSL mixer, histogram, crop/straighten/turn/mirror, before/split/after, undo, presets, copy/paste, edited thumbnails. Not yet: tone curve, clarity, lens/profile corrections. While a slider is dragged the picture draws at half size.

## Next
- 1b: watch folders for new files; mark missing files; drag photos onto albums; 100% zoom in the viewer; small stars and flags in the filmstrip.
- 2b: tone curve, clarity, a history list, paste to many in the grid with a chooser.
- 3 RAW and HEIC: RAW decode with camera color, DNG, HEIC (optional bundled library).
- 4 Local edits: brush, linear and radial masks, spot removal.
- 5 Output: export (JPEG, PNG, WebP, TIFF) with resize, output sharpening, watermark; batch export; contact sheets.
- 6 Assistant: shared Sedge assistant (cloud services and local models) for culling, tags and plain-words edits.
- 7 Release: .deb, Windows installer, Mac DMG, Grove Discover entry, website card, final icon.

## Decisions
- RAW decoding license (LGPL crates vs own decoder): open.
- HEIC needs a bundled C library: open.
