# Glint development plan

Glint is its own app (no ArtCraft code), Rust, for Linux, Mac and Windows, in the Sedge look.

## Phase 0 and 1: setup and library — done (0.1.0)
Workspace, shared kit, catalog, import, thumbnails, grid, viewer, ratings, flags, labels, albums, search.

## Next
- 1b: watch folders for new files; mark missing files; drag photos onto albums; 100% zoom in the viewer; small stars and flags in the filmstrip.
- 2 Develop: edit stack per photo (exposure, contrast, highlights, shadows, whites, blacks, white balance, vibrance, saturation, tone curve, HSL, sharpen, noise, vignette, crop and straighten), before and after, history, copy and paste settings, presets.
- 3 RAW and HEIC: RAW decode with camera color, DNG, HEIC (optional bundled library).
- 4 Local edits: brush, linear and radial masks, spot removal.
- 5 Output: export (JPEG, PNG, WebP, TIFF) with resize, output sharpening, watermark; batch export; contact sheets.
- 6 Assistant: shared Sedge assistant (cloud services and local models) for culling, tags and plain-words edits.
- 7 Release: .deb, Windows installer, Mac DMG, Grove Discover entry, website card, final icon.

## Decisions
- RAW decoding license (LGPL crates vs own decoder): open.
- HEIC needs a bundled C library: open.
