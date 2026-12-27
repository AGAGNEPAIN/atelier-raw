<p align="center">
  <img src="docs/icon.png" width="112" alt="">
</p>

<h1 align="center">X Raw Lab</h1>

<p align="center">
  Develop your Fujifilm RAW photos on your Mac or your Android phone, using your camera's own image engine.<br>
  Film simulations, camera recipes, batch processing and cropping in one window.
</p>

<p align="center">
  macOS 12+ (Apple Silicon) · Android 10+ · English and French
</p>

<p align="center">
  <a href="../../releases"><b>Download for Mac or Android</b></a>
</p>

![X Raw Lab with a photo developed by the camera](docs/hero.jpg)

<sub>All screenshots use computer-drawn demo pictures.</sub>

## How it works

Plug your camera into your Mac or phone with a USB cable. X Raw Lab sends the RAW
file to the camera, the camera develops it with the settings you picked, and the
finished JPEG comes back to you. The colours and grain are the real ones from your
camera, not an imitation.

## Now on Android too

No computer needed: plug the camera into your phone, pick a recipe and save the
JPEG, ready to share. You can also copy RAW files from the card, crop and
straighten, develop several at once, and edit or reorder your camera recipes.

## Features on Mac

### Recipes

- See the seven custom settings (C1–C7) stored in your camera and apply one with a single key.
- Put C1–C7 in the order you want with drag and drop.
- Keep as many recipes of your own as you like: create, rename, reorder, import and export them.
- Edit a recipe directly and send it to the camera. The previous setting is backed up on your Mac first.
- Find out which recipe a photo was shot with.

![Editing a camera recipe](docs/editor.jpg)

### Batch processing

Select several photos, apply a recipe to all of them and develop them in one go.
You can also copy the settings of one photo to the others.

![Five photos selected for batch development](docs/batch.jpg)

### Crop and straighten

Free or fixed ratios (3:2, 4:3, 1:1, 5:4, 7:5, 16:9, 65:24), vertical or
horizontal, fine straightening and quarter turns. Your original file is never
modified.

![Cropping a photo](docs/crop.jpg)

### Before and after

Show the shot as taken next to the developed version, or hold **A** to flip to the
previous look. Pinch to zoom in and check the details.

![Side-by-side comparison](docs/compare.jpg)

### Export

Choose the JPEG quality, size, maximum file weight and file name suffix, or pick a
ready-made preset. Existing files are never overwritten.

![Export options](docs/export.jpg)

### And also

- **Auto adjust**: corrects exposure, highlights and shadows from the histogram.
- **Filters**: show only RAW or JPEG files, edited photos, or RAW files without a JPEG.
- **Histogram** with a warning for blown highlights and crushed shadows.
- **Camera card view**: browse the photos on the card and copy them to your Mac.
- **Undo and redo**, and your edits are still there after you quit.
- **Updates from the app**: an **Update** button appears in the top bar when a new version is out. You can also choose **Check for Updates…** in the app menu.
- **English or French**: the app starts in English; switch with the **EN / FR** button or `⌘L`.
- A **keyboard shortcut** for every action (press **H** to see them all).

## Install

### Mac

1. Download the zip from the latest [release](../../releases/latest), open it and
   drag **X Raw Lab** into your **Applications** folder.
2. The app is not notarized by Apple, so macOS blocks it the first time. Open
   **System Settings → Privacy & Security**, then click **Open Anyway**.

After that, updates install from inside the app. It asks GitHub for the latest
release when it starts; nothing else is sent.

### Android

1. On your phone, open the [releases](../../releases), download the APK from the
   newest one that has one, and open it.
2. If Android asks, allow your browser to install apps.

To update, install the new APK over the old one: your recipes are kept.

## Connect your camera

| What you want to do | USB connection mode on the camera |
|---|---|
| Develop photos, manage C1–C7 | **USB RAW CONV./BACKUP RESTORE** |
| Browse and copy the photos on the card | **USB CARD READER** |

With a phone, use a USB-C cable that carries data, and turn **USB POWER SUPPLY**
off in the camera menu.

Tested with a Fujifilm X-T4 and a Pixel 9 Pro. Other cameras and phones may work
but have not been checked.

## Main shortcuts on Mac

| Keys | Action |
|---|---|
| `⌘O` | Open a folder |
| `←` `→` | Previous / next photo (`⇧` extends the selection) |
| `1`…`7` | Apply camera recipe C1–C7 |
| `⇧1`…`⇧9` | Apply one of your own recipes |
| `0` | Back to the settings used when shooting |
| `E` | Edit the applied recipe |
| `C` | Crop |
| `S` | Side by side |
| `⌘U` | Auto adjust |
| `⌘Z` / `⌘⇧Z` | Undo / redo |
| `⌘E` | Develop and export |
| `⌘L` | English / French |
| `⌘⇧U` | Check for updates |
| `H` | All shortcuts |

## Build from source

You need [Rust](https://rustup.rs).

```sh
cargo test
sh packaging/build-app.sh   # creates dist/X Raw Lab.app and its zip
```

For Android, you also need the Android SDK and NDK, and
[cargo-ndk](https://github.com/bbqsrc/cargo-ndk):

```sh
sh android/build.sh
```

To publish a version, update `version` in `Cargo.toml`, commit, then push a
matching tag. GitHub Actions builds both apps and creates the release.

```sh
git tag v1.2.3
git push origin main v1.2.3
```

For an Android-only version, tag `android-v1.2.3` instead: it does not replace
the latest Mac release.

---

<sub>Personal project, not affiliated with or endorsed by FUJIFILM. Fujifilm and
film simulation names are trademarks of their owner.</sub>
