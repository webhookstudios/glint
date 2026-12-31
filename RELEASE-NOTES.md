# Glint 0.38.4

- **New icon:** a photo shown before and after editing, in Glint's green.
- **New: AppImage for Linux.** One file that runs without installing.

## Glint 0.38.3

- **Export window:** smaller slider handles, with the numbers beside them lined up.

## Glint 0.38.2

- **The ⋯ button next to People is smaller**, in line with the heading.
- **Its menu stays open while you tick options** (sort order, how many photos a group needs,
  "Look for faces in new photos", "Show hidden groups"). It closes when you click outside it or
  choose an action.

## Glint 0.38.1

A check of the Develop screen and the rest of the app.

- **Fixed: the Copy / Paste / Sync / Reset all buttons at the bottom of Develop were cut off** in the
  narrow side panel ("Reset all" showed as "Re"). They now wrap onto a second line.
- **Fixed: slider names that did not fit** (Noise reduction, Remove halos). The name column is wider
  and the slider is now called **Noise**.
- **A clear warning if the library file cannot be opened** (for example another copy of Glint is
  using it). Before, Glint showed an empty library and quietly saved nothing.
- Masks that sort brightness values can no longer stop Glint on an odd pixel value.
- The Picture models menu now mentions the face models too.

## Glint 0.38.0

- **Add a camera from a DNG file.** In Develop, a RAW photo's **Camera colors** menu now has **Add
  colors from a DNG file…**. Pick a DNG made from your camera's RAW files (any free DNG converter
  will do) and Glint reads the camera's color data from it, so bodies that are not in Glint's table
  (Olympus, Pentax, Leica and others) get proper colors. The camera is saved under **Your cameras**
  for your other photos, and a small x there forgets it. Nothing is sent anywhere or added to
  Glint; it is your own file's data.

## Glint 0.37.1

- **Pick the camera whose colors a RAW photo uses.** Open a RAW photo in Develop and the Light tab
  starts with **Camera colors**. It says **Automatic** with the camera Glint matched from the file;
  open it to choose another camera, listed by brand (Canon, Nikon, Sony, Fujifilm, Hasselblad and
  the others Glint has measured colors for). Pick Automatic to go back. The choice is remembered for
  that file, applies to its virtual copies, and is used for the editing picture, the thumbnails
  and export. Your edits stay as they are.

## Glint 0.37.0

- **New photos are looked at for faces on their own.** After you have run "Look for faces" once,
  photos you add later are scanned in the background (stop it with Stop; it does not restart until
  more photos arrive). Turn it off in the People ⋯ menu: **Look for faces in new photos**.
- **A "Maybe" review for people you named.** Faces in new photos that look like someone you named
  are not added silently. They show in the sidebar under **Maybe**, one fold per person, with every
  face already ticked. Untick the wrong ones and press **Add N to Alex**. Unticked faces go to the
  group they fit best. **None of them** sends them all elsewhere. Only people you named get this;
  unnamed groups fill as before.
- **Three more presets:** **Golden hour** (warm light, soft orange highlights), **Airy** (bright,
  light and open) and **Film** (lifted blacks, muted color, a teal-and-gold tint).
- **The Sky mask is gone.** The 99 MB sky model (whose training data has research-only terms) is
  no longer used or offered, and the Assistant no longer proposes sky masks. Sky masks already on
  your photos keep working, found from the picture's colors. The Subject mask is unchanged apart
  from no longer using the sky model's people finder.

## Glint 0.36.2

- **Fixed: clicking Themes closed the main menu.** The menu now stays open while you open Themes,
  pick a theme or tick a checkbox. It closes when you choose an action or click outside it.
- **The Themes part of the main menu folds away and starts folded.** Click Themes to open it (the
  light, dark and system buttons and the theme swatches). The menu is much shorter without it.
- **Fixed: the circle on the thumbnail size slider (bottom right of the grid) was too big.** It is
  now a small handle that fits the slider.

## Glint 0.36.1

- **Shorter People list.** The ⋯ menu next to People now has **Unnamed groups: show those in at least**
  1, 2, 3, 5, 10, 20 or 50 photos. Pick a bigger number and the many small groups drop out of the
  list. The default is 2 (as before, groups seen in one photo are tucked away). People you have
  named always stay in the list, and the small groups are still there if you lower the number again.
  This replaces the "Show faces seen in one photo" checkbox.

## Glint 0.36.0

- **Hide a person from the right-click menu.** Right-click a group in People and choose **Hide this
  person** (it was worded "Not a person, or hide" before). Hidden groups stay out of the list; show
  them again from the ⋯ menu ("Show hidden groups"), where the same menu item brings one back.
- **Sort the People list.** The ⋯ menu next to People has **Sort people by**: **Number of photos**
  (most first, the default) or **Name** (named A to Z, then the unnamed, biggest first). Glint
  remembers your choice.

## Glint 0.35.4

- **People are listed by number of photos, most first.** Named and unnamed groups sit in one list
  sorted by how many photos they are in (ties go alphabetically), so the people you photograph
  most are always at the top.

## Glint 0.35.3

- **Fixed: naming a person (and renaming or creating an album) did nothing when you pressed Enter.**
  Type the name and press Enter and it is saved; clicking away or pressing Esc cancels.

## Glint 0.35.2

- **Checked on a copy of a real library** (about 3,000 photos: JPEG, RAW, HEIC, PNG, WebP, 316 with
  places). Browsing by year and folder, the Map, Develop on each file type with the new noise tools,
  and People all worked. Opening a library took under 10 ms, and every year or folder opened in a
  few milliseconds. Looking for faces in all 3,000 photos took about 3.5 minutes and found 6,400 faces.
- **People are kept apart a little more strictly.** In that library the largest groups sometimes held
  two similar-looking people. Glint now needs a closer match to put a face in a group. The number of
  useful groups stayed the same, and the biggest groups are purer. You can still join groups that
  are one person (Same person as…, or Ctrl+click several).
- **Map pins no longer overlap.** Photos on either side of an invisible grid line were drawn as two
  pins sitting on top of each other; they now count as one.

## Glint 0.35.1

- **Joining people is easier.** If Glint keeps the older and younger look of someone (or glasses
  and no glasses) as separate groups, you can now join them two ways. Right-click a group and
  choose **Same person as…**: the list shows every group with its face picture, named or not, so
  you can pick the right one. Or **Ctrl+click** (or Shift+click) several groups to tick them,
  then right-click one and choose **Join the ticked groups**.
- The joined group keeps a name if any of the groups had one (the biggest named one), and the
  photos of all of them are together.

## Glint 0.35.0

- **People.** Glint can now group your photos by who is in them. In the sidebar, under People,
  press **Download the face models** (two small files, 39 MB together, from a public model
  collection), then **Look for faces**. It works through your library in the background and
  shows a group for each person it recognizes, with a small face picture and the number of photos.
- **Name them.** Right-click a group and choose Name this person. Click a person to see all their
  photos, with the usual filters, ratings and exports. Their name also shows in the photo's
  details, where the x takes that photo out of their group if Glint got it wrong.
- **Tidy up.** Right-click to join two groups that are the same person ("Same person as…"), or
  hide a group that is not a person. The ⋯ menu shows groups seen in only one photo, shows hidden
  groups, and can forget every face and name.
- **It stays on your computer.** The models run locally. Faces, names and the numbers used to match
  them are stored in your catalog and are never sent anywhere. Your photos are not changed.
- Glint leans toward keeping people apart rather than joining the wrong ones, so one person can
  appear as two or three groups (different glasses, lighting or age): join them with Same person as.
  On a test of 150 of your photos, 230 faces were found and the biggest group was one person.
- Small, blurry or turned-away faces are skipped, and some may still be grouped wrongly.
- New photos are looked at only when you press Look for faces again; it shows how many are new.

## Glint 0.34.0

- **Map view.** Press **M**, or the pin button at the right of the bar above the grid, to see the
  photos you are looking at on a world map. Photos that have a place (most phone photos) show as
  pins; photos close together group into one pin with a count.
- **Click a pin** to select its photos and see them in a strip at the bottom; **double-click** one
  to open it. Scroll to zoom, drag to move, double-click the map to zoom in, **Show all** to zoom
  back to where your photos are. Esc or the arrow goes back to the grid.
- **It works offline.** Countries and coastlines are drawn by Glint from outlines stored inside the
  app (Natural Earth, public domain), with degree lines for orientation. Nothing is downloaded and
  nothing about where you took photos leaves your computer.
- The map follows the grid's filters, so a rating filter or an album shows just those photos.
- No street names or city labels (that would need an online map), and Antarctica is not drawn. Photos
  at exactly 0°, 0° are treated as having no place, since that is what cameras write when they
  have no GPS signal.

## Glint 0.33.0

- **Better noise reduction.** The Noise reduction slider now compares small patches of the
  picture and averages only places that look alike, so grain in skies and walls calms down while
  edges, thin lines and texture stay. Before, it blurred everything that was not a strong edge.
- **New Color noise slider** (Detail section) for the colored speckle in dark, high-ISO shots. It
  smooths color only and keeps color edges.
- Works in Develop, exports, copy and paste of settings, and the assistant. Existing photos with
  noise reduction set look cleaner than before; photos without it are unchanged.
- No downloads: it runs on your computer with no model. On a test photo with strong added grain,
  an 8-megapixel picture took about a third of a second.

## Glint 0.32.1

- **Subject masks with people, retuned** on 45 of your photos that the sky model sees people in.
  Pictures where people take up under 3% (was 2%) are treated as having no people: below that the
  model mostly finds specks and mistakes, like a hand on a tablet screen or a far-off crowd, and
  the general subject finder does better. From 3% up to 15% the mask takes people and whatever
  else stands out (a dog, a car, a heater held in a hand). Above 15% people alone are the
  subject, which gave clean outlines for portraits, groups and a classroom. The 15% line stayed
  where it was: just below it, photos of a pet or an object with a person's arm in the corner
  were better with both, just above it, people alone were better.

## Glint 0.32.0

- **Subject finds people more exactly.** With the sky model downloaded (it also recognizes
  people), a Subject mask outlines the people in a picture, not nearby buildings or furniture.
  In a group photo in front of a castle the mask is just the people; for a portrait it is the
  person's outline.
- When people are small in the picture, the mask takes them and whatever else stands out, like a
  dog beside them. With the subject model too, both are used; with either one alone, that one is
  used. With neither, Subject works as before.
- Nothing new to download: this uses the models from 0.30 and 0.31, found under **Picture
  models** in the main menu.

## Glint 0.31.0

- **A sky model for the Sky mask.** A second optional download (99 MB) finds the sky much more
  exactly: skylines around trees and roofs come out clean, and indoor photos with bright walls
  no longer count as sky. Press **Download the sky model** under a Sky mask's options, or use
  **Picture models** in the main menu. Like the subject model it runs on your computer, is
  checked against a fixed fingerprint, and can be removed again. Without it, Sky works as before.
- On test photos it picked the sky behind a castle, between tree branches and over a stadium,
  and left an office, a portrait and a stack of paper towels with no sky at all.
- The first Sky mask after Glint starts takes about a second while the model loads.
- Plain, flat light areas with nothing around them, like a blank white wall filling the whole
  picture, can still be taken for sky: check Show mask.

## Glint 0.30.0

- **A much better Subject mask.** Glint can now use a small picture model (a 4.4 MB download)
  to find the main thing in a picture: a person, an animal, an object. On test photos it picks
  a bear on a path, people in front of a castle and a whiteboard page where the picture-based
  finder grabbed the wrong area. It runs on your computer; nothing is sent anywhere.
- **Download it when you want it.** In Local edits, add a Subject mask and press **Download the
  subject model**, or use **Picture models** in the main menu (also where you remove it). Glint
  checks the file against a fixed fingerprint before keeping it. Without the model, Subject
  masks work as before.
- Existing Subject masks use the model as soon as it is installed. Reach and Feather still work.
- The first mask after Glint starts takes about a second while the model loads; after that it is
  quick, and small tone changes do not run it again.

## Glint 0.29.0

- **Camera details in every export format.** Exported PNG, WebP and TIFF files now keep the
  camera, lens, exposure settings and date, as JPEG already did, and the Details choice in Export
  shows for every format. Where it was taken is still copied only if you tick **Keep where it was
  taken**. The picture itself is not changed, and your original is never touched.
- Combined with 0.25, a PNG can carry both its color profile and its details.

## Glint 0.28.0

- **Locate…** for missing photos. Right-click a missing photo (or use the button in the details
  panel), choose **Locate…**, and pick the file where it is now. The photo keeps its rating,
  flag, label, settings, snapshots, albums and virtual copies, and points at the new file.
- **Moved a whole folder?** Locate one photo and Glint looks for the other missing photos from
  the same old folder, by file name, in the new folder, and reconnects them all at once.
- A file that is already in Glint as another photo is refused, so two entries never fight over
  one file.

## Glint 0.27.0

- **Missing files are marked.** When a photo's file has been moved, renamed or deleted outside
  Glint, its picture is dimmed with a red **Missing** tag, and the details panel says so. Glint
  checks when it starts, once a minute after that, and when you choose **Check for missing
  files** in the main menu. Nothing is removed on its own, and the photo's rating, settings and
  album places are kept.
- A **Missing files** entry appears in the sidebar while there are any. Click it to see them,
  right-click it (or use the main menu) for **Remove these from Glint…**, which asks first.
- A missing photo cannot be opened for editing (there is nothing to edit); if the file comes
  back, for example when a drive is plugged in again, the mark goes away on the next check.

## Glint 0.26.0

- **Watch folders.** Glint can keep an eye on a folder and bring in new photos that appear in it
  while Glint is open, like pictures copied from a card or saved by another program. Use
  **Watch a folder…** in the main menu, or right-click a folder in the sidebar and choose
  **Watch for new photos**. Watched folders show an eye in the sidebar. Subfolders are included.
- It looks every 10 seconds, adds only photos that are not already in Glint, and waits until a
  file has been left alone for a few seconds so a photo still being copied is not read half done.
  A short message says how many were added; your view is not changed.
- Stop with **Stop watching** (right-click the folder, or main menu, Watched folders). Photos
  already added stay. Nothing is deleted when a file disappears from a folder.

## Glint 0.25.0

- **Export in another color space.** The Export window has a new **Color space** choice: sRGB
  (the default, works everywhere), Display P3 or Adobe RGB. The colors are converted and the
  profile is saved inside the JPEG or PNG, so other programs show them correctly. WebP and TIFF
  files are always saved as sRGB, and the window says so.
- Photos are drawn in sRGB inside Glint, so a wider space helps when the picture is shown or
  printed somewhere that understands the profile, not by adding colors the picture did not have.

## Glint 0.24.0

- **Soft proofing.** In Develop, press **Y** (or the printer button in the top bar) to see the
  picture the way another color space or a printer would show it. Choose the target from the
  menu that appears: sRGB, Display P3, Adobe RGB, any printer, paper or screen profiles found on
  this computer, or **Choose a profile file…** for your own .icc file (RGB or CMYK).
- **Mark colors it can't show** paints grey over colors the chosen profile cannot reproduce, so
  you can see which parts of a picture will print duller before you print. Pictures are drawn
  in sRGB, so a wider profile such as Display P3 or Adobe RGB shows everything and marks nothing;
  the marks matter most for print (CMYK) profiles.
- Proofing only changes what you see. Your edit, the saved photo and exports are not affected.
  A file that is not a usable profile shows a message in the top bar.

## Glint 0.23.0

- **Survey.** Select a set of photos and press **N** (or right-click and choose **Survey**) to
  see up to 24 of them whole on one screen, laid out to fill the window. Click one to give it the
  focus, then rate, pick, reject or label it with the usual keys, or use the stars under each
  picture. The cross takes a photo out of the survey without changing it. Esc returns to the grid
  with everything still selected. For a closer look at a few, use Compare (C).

## Glint 0.22.0

- **Save as a copy or over the original.** The Export window has a new **Save as** choice. **A new
  copy** is the default, as before: new files go in the export folder. **Over the original**
  writes the edited picture over the photo's own file (full size, same format: JPEG, PNG, WebP or
  TIFF). Glint asks for a yes first, and keeps each old file in a "replaced originals" folder
  in its data folder, so nothing is lost.
- Camera RAW, HEIC and other formats Glint cannot write are skipped, as are photos with nothing to
  save. When it is done, the edit is part of the file, so that photo's settings are cleared.
- The choice goes back to **A new copy** every time you open Export.

## Glint 0.21.0

- **Edit a copy, keep the original.** The first time you change a photo that has never been
  edited, Glint makes a virtual copy of it and puts your edit on the copy. The original stays
  exactly as it was, and you stay on the picture you were working on (now the copy). Further
  changes go on the same copy. Only the first change makes a copy; just opening Develop does not.
- Turn it off with **Edit a copy, keep the original** in the main menu, and edits go on the photo
  itself. Photos that already have edits, and copies, are always edited in place. Your files are
  never changed either way.
- Paste, Sync and the Assistant still apply directly to the photos you choose, and can be undone.

## Glint 0.20.0

- **Compare view.** Select two to four photos and press **C** (or right-click and choose
  **Compare**) to see them side by side, 2 across, 3 across or 2 by 2. Scroll to zoom and drag to
  move: every photo zooms and moves together, so you can check the same spot, like an eye or a
  sign, in each shot. Double-click toggles between whole picture and close-up.
- Click a photo to give it the focus (outlined), then rate it, pick it or reject it with the usual
  keys, or use the stars and buttons under each picture. Rejected photos leave the comparison.
- **Keep only this** picks that photo and rejects the others in one step. Rejected photos are
  hidden, and the Rejected filter brings them back. Esc returns to the grid with all of them
  still selected.

## Glint 0.19.0

- **Stacks.** Group photos that belong together, like a burst or a few tries at the same shot,
  so they show as one thumbnail. Select two or more and choose **Stack photos** (right-click, or
  Ctrl+G); the first becomes the top. A number on the thumbnail shows how many are inside. Click
  it to open or close the stack. **Make top of stack** picks which photo shows when it is
  closed, and **Unstack** (Ctrl+Shift+G) puts them all back.
- **Stack bursts** finds shots taken within 2 seconds of each other, same camera and folder,
  and stacks them for you. It uses your selection, or everything shown when fewer than two are
  selected. Photos already in a stack are left alone.
- A closed stack is removed from Glint as a whole. Ratings, flags and exports act on the photo you
  can see. Open the stack to treat each photo on its own.
- Older catalogs get the new column on first open; nothing else changes.

## Glint 0.18.0

- **Undo for changes to several photos.** Paste, Sync, Reset and Assistant changes can now be
  taken back. A message with an **Undo** button appears after each one (it stays for a few
  seconds), and **Ctrl+Z** in the library or **Ctrl+Alt+Z** anywhere undoes the last one;
  **Ctrl+Shift+Z** or **Ctrl+Alt+Shift+Z** puts it back. Each photo returns to exactly what it
  had, including photos that had no settings at all. The last 30 changes are kept while Glint is open.
- While editing one photo, Ctrl+Z still steps through that photo's own changes as before.

## Glint 0.17.0

- **Virtual copies.** Make another version of a photo without duplicating the file: right-click
  and choose **Make virtual copy**, press Ctrl+' , or use the button in the details panel. The
  copy starts with the same settings, rating, flag, label and snapshots, then goes its own way,
  so you can try a black and white version or a different crop and keep both. A small copy mark
  shows on the grid and in the strip below while developing.
- Copies share the one file (and the one developed RAW picture), so they cost almost no space.
  Exports of a copy get " copy" added to the name. Removing the original from Glint also removes
  its copies; removing a copy leaves the original.
- Older catalogs are upgraded the first time they are opened. A backup of the old catalog is kept
  next to it as `catalog.db-before-copies`.

## Glint 0.16.0

- **Sync settings.** Select two or more photos and choose **Sync settings…** (right-click, or
  Ctrl+Shift+S). The photo you clicked last is the source; pick which groups of its settings go
  onto the rest (white balance, tone, curve, color, mixer, grading, detail, effects, masks,
  crop). Nothing is copied to the clipboard, so your copied settings stay as they were.
- **Even out brightness.** An option in the same window sets each photo's exposure so it looks
  as bright as the source, handy for a run of shots taken as the light changed.
- **While developing**, Ctrl+click (or Shift+click) photos in the strip below to pick where to
  sync to, then press **Sync…** under the settings. Clicking a photo without a key still opens it.
- Fixed: the Paste settings window could show a second, empty window on top of it.

## Glint 0.15.0

- **Lens fixes.** In the Crop tool, a new Lens section has **Distortion** (plus straightens
  lines that bow outward, minus the other way; the picture is zoomed just enough to avoid empty
  corners) and **Color fringing** (red and blue edges that grow toward the corners). "Auto fix
  color fringing" measures your picture's edges and sets it, and says so when there is nothing
  to fix.
- **Remove halos** (Detail tab) fades the purple and green halos next to bright edges. Only pixels
  near strong edges are touched, so purple flowers and green leaves keep their color.
- Lens settings copy and paste with the turn and crop; Remove halos with the Detail settings.

## Glint 0.14.0

- **Perspective.** In the Crop tool, a new Perspective section has Vertical and Horizontal
  sliders for pulling converging lines straight (a building shot from below, a page photographed
  at an angle). The picture is zoomed just enough that no empty corners show. "Auto straighten
  lines" finds leaning walls and horizons and sets both sliders for you; it leaves pictures
  that are already straight alone, and you can fine-tune the result. Perspective copies and
  pastes with the rest of a photo's turn and crop.

## Glint 0.13.0

- **Snapshots.** In Develop, open History and save the picture's whole look under a name
  (crop and masks included). Click a snapshot to go back to it; that is a normal step you can
  undo. Delete ones you no longer need. Each photo has its own list, and it is kept in your
  catalog, so snapshots are still there next time.

## Glint 0.12.1

- **The Assistant can edit parts of a picture.** Ask for things like "a deeper blue sky", "brighten
  the subject" or "lift just the shadows" and it proposes a Sky, Subject, Brightness or Color
  mask with the change inside it. You see exactly what it will do (for example "only the sky:
  exposure -0.6, saturation +25") and approve it as usual. Asking again replaces that mask
  instead of stacking a second one.

## Glint 0.12.0

- **Exported JPEGs keep their details.** Camera, lens, exposure settings and date are written into
  the exported file (new "Details" choice in Export). Where it was taken is only copied if you
  tick "Keep where it was taken". Your original is never changed.
- **Clipping warning.** Press J (or the warning icon in the top bar) to paint blown-out areas red
  and pure black areas blue on the picture, so you can see what the Highlights, Whites and
  Blacks sliders are doing.

## Glint 0.11.1

- **Wider white balance.** Temperature and Tint now go to +-200, so strong color casts (indoor
  bulbs, shade, sunsets) can be fully corrected, including from Auto white balance and the
  eyedropper. Existing settings are unchanged.
- **Kelvin guide.** A small "About 5,500 K" line under Temperature shows a rough color temperature
  (higher is warmer). It is a guide, not a camera reading.

## Glint 0.11.0

Much better RAW pictures, and easier moving around in Develop.

- **RAW pictures look right.** RAW files are now developed with a gentle tone curve that keeps
  detail in skies and bright areas instead of clipping them, lifts dark shots without a milky
  haze, and keeps colors rich. Measured against the camera's own pictures on 24 RAW photos, the
  overall difference dropped by about a quarter and highlights and shadows are much closer.
  RAW photos you edited before will look a little different (they are redeveloped); your
  slider settings are kept.
- **Auto white balance is more careful.** It looks only at nearly grey parts of the picture, so a
  blue sky or green hedge no longer pulls the result, and it leaves the picture alone when there
  is nothing grey to judge by. The eyedropper now ignores spots that are blown out or nearly black.
- **Type a value.** Double-click the number next to any slider, type, then press Enter.
- **Zoom and move.** Scroll to zoom toward the pointer, drag to move, double-click (or press Z)
  to jump between fitted and close up.
- **Filmstrip.** A strip of pictures along the bottom of Develop lets you jump to another photo
  without going back to the library. Edited photos have a small dot.

## Glint 0.10.0

Masks that find their own area, plus two quick helpers.

- **New masks** in Local edits: Sky, Subject, Brightness range and Color range. Sky finds smooth
  sky (blue, cloud, haze, sunset) joined to the top of the picture and stops at roof lines, wires
  and poles. Subject picks what stands out from the edges of the picture. Brightness picks
  everything between two levels. Color picks everything near a hue, and you can click the picture
  to choose it. Each has Invert and Show mask like the others, and none of them need a
  download: they work from the picture itself. They are best-effort picks, not artificial
  intelligence, so check Show mask and adjust Reach.
- **Auto tone** (Light tab) sets exposure, contrast, highlights, shadows, whites and blacks from
  the picture as a starting point.
- **White balance eyedropper** next to Auto white balance: click something that should be grey or
  white.
- Pasting a Sky, Subject or range mask onto another photo works, since they find their area again.

## Glint 0.9.2

The Assistant now knows about clarity, tone-curve contrast and color grading. It can suggest, for
example, teal shadows and warm highlights, or a little more punch from an S-curve, and you still
approve every change before it is applied.

## Glint 0.9.1

The Crop and Local edits panes now match the new Develop screen: serif titles, section headings
with Reset links, and the same compact sliders. Straighten, brush size, feather, flow and spot
settings use them too. The mask buttons wrap instead of running off the pane, and the extra Done
buttons in these panes are gone (switch tools on the rail, or use Done in the top bar).

## Glint 0.9.0

A calmer, more professional Develop screen. A tool rail runs down the left edge (Edit, Crop,
Local edits, Presets, History, and the Assistant). The Edit pane has a serif title, a histogram
and five small tabs (Light, Tone curve, Color, Detail, Effects) instead of one long scroll.
Sliders are compact: a thin track filled from the middle, the value on the right, and a
double-click to reset. Temperature and Tint show their colors. Each section has its own Reset
link; Copy, Paste… and Reset all stay at the bottom. Presets and History have their own panes,
and the top bar now has Export and Done.

## Glint 0.8.0

History list and paste chooser. Develop has a History section listing every step of the session
in words (for example "Exposure +0.40"); click a step to go back or forward to it. Ctrl+Alt+V
(or right-click, Paste settings…) opens a chooser to paste only some of the copied settings:
white balance, tone, curve, color, mixer, grading, detail, effects, masks, and optionally the
crop. Ctrl+Shift+V still pastes everything except the crop.

# Glint 0.7.1

Auto white balance and color grading. In Basic, "Auto white balance" makes the average color
neutral (it ignores very bright, very dark and very colorful areas) and sets Temperature and
Tint, which you can then adjust. The new Color grading section has a wheel each for shadows,
midtones and highlights: drag in a wheel to pick the tint (angle is the color, distance is how
strong), use the slider under it to lighten or darken that range, and Balance moves the split.

# Glint 0.7.0

Tone curve and clarity. The Develop panel has a Tone curve section (all colors, or red, green and
blue on their own): click to add a point, drag to move it, double-click to remove it. Clarity
(in Detail) adds or softens local contrast. Fixed: Glint could be reported as "not responding"
while a file window (import, export folder) was open; those windows no longer freeze it. Picking
several photos to import now imports all of them.

# Glint 0.6.0

Assistant. Press Ctrl+J (or the sparkle button). Ask in plain words to pick the best photo of a
series, rate or label a selection, build an album, or suggest an edit. It can list your photos
and look at a few at a time as small pictures, then proposes changes; nothing happens until you
press Apply. Works with Claude, ChatGPT, Gemini, Kimi, any chat-completions address, or a local
model through Ollama (Download button in the setup panel; nothing leaves your computer). API
keys are kept in a private file on this computer. Not yet: subject and sky masks.

# Glint 0.5.0

Export. Press Ctrl+Shift+E (or right-click, or the main menu) to export the selected photos with
their edits: JPEG, PNG, lossless WebP or TIFF, at full size, a long edge or a percent, with
optional output sharpening and a text watermark. Contact sheets lay photos out on Letter, A4 or
square pages. Exports run in the background with a progress bar and a stop button. Files are never
overwritten; a taken name gets a number. Originals are never touched. Camera details (EXIF) are
not copied into exported files yet. New icon.

# Glint 0.4.0

Local edits. Press M in Develop for brush, linear and radial masks, each with its own exposure,
contrast, highlights, shadows, whites, blacks, temperature, tint, vibrance and saturation. Spot
removal heals or clones round patches and lets you move the source. Masks and spots are saved
with the photo and show in thumbnails. Copy and paste settings brings gradients but never
another photo's spots or brush strokes.

# Glint 0.3.1

RAW now uses only MIT and Apache-2.0 code. Camera RAW files are read with craft-raw and developed
by Glint itself (black level, white balance, demosaic, camera colour). Cameras with no colour data
of their own use measured camera tables; cameras missing from the tables look a little muted.
RAW files are developed at about half a second on a typical 24 MP file.

# Glint 0.3.0

RAW and HEIC. Import camera RAW files and phone HEIC photos. RAW files browse quickly with the
camera's own picture; editing works on the real RAW data. Originals are never changed.
