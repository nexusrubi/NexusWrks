# NexusWorks

NexusWorks is a Blender-style 3D app for **Android, iPhone/iPad and desktop**. It's written in Rust with [macroquad](https://github.com/not-fl3/macroquad).

![logo](assets/logo.png)

## Features

* **Blender-style layout.** The top bar has the File, Edit, Render, Window and Help menus plus workspace tabs (Layout, Modeling, Shading, Animation). The 3D viewport has a header (View, Select, Add, Object), a tool shelf, a navigation gizmo, an Outliner, a Properties editor with Render, World, Object and Material/Data tabs, a Timeline and a status bar.
* **Dark theme** with Blender's colours, rounded panels, collapsible property panels, and number fields you drag to change.
* **3D viewport:**
  * Z-up world with a floor grid, coloured axes and a 3D cursor.
  * Wireframe, Solid and Material Preview shading.
  * Orange outline around selected objects.
  * Move, rotate and scale gizmos, with optional snapping.
  * Perspective and orthographic views. Tap an axis on the navigation gizmo to jump to Front, Right, Top or another axis view. You can also look through the scene camera.
* **Objects:** plane, cube, circle, UV sphere, icosphere, cylinder, cone, torus, empty, point light and camera. You can duplicate, delete, hide and unhide them, and clear their location, rotation or scale. Undo and redo are supported.
* **Materials:** base colour (palette or RGB), metallic and roughness. Lights have colour and power. Cameras have a focal length.
* **Animation:** insert keyframes, auto-keying, and a timeline with scrubbing, playback, and jumping to the previous or next keyframe. Keyed fields turn yellow or green, as in Blender.
* **Rendering:** F12 renders the scene through the scene camera at the resolution you choose.
* **Mobile-friendly:**
  * Large touch targets.
  * Tap to select, drag to orbit, two fingers to pan and pinch to zoom.
  * Drag the gizmo handles, or drag a selected object, to move it.
  * In portrait mode, the Outliner and Properties move to a tabbed bottom panel.
  * Window → Larger/Smaller Interface changes the size of the interface.
* **Desktop shortcuts** (Blender-style): `G R S W`, `Shift A`, `Shift D`, `X`, `A`/`Alt A`, `H`/`Alt H`, `I`, `Space`, numpad views, `Home`, `F12`, `Ctrl Z`. Help → Shortcuts & Gestures lists them all.

## Downloads (APK & IPA)

Each push runs [`.github/workflows/build.yml`](.github/workflows/build.yml). It builds:

* `NexusWorks.apk`: Android 5.0+ (arm64-v8a, armeabi-v7a, x86_64), signed with a debug key so it can be sideloaded.
* `NexusWorks.ipa`: iOS/iPadOS 13+, **unsigned**. Sign it with your Apple ID (Sideloadly, AltStore) or your developer certificate before installing.

You can download both files from the repository's **Releases** page (pre-release `latest-<branch>`) or from the workflow run's artifacts.

## App icon

Everything comes from **`assets/logo.png`**. To change the icon, replace that file and run:

```sh
python3 scripts/gen_icons.py   # needs Pillow
```

This regenerates:

* the Android launcher icons (`android/res`, adaptive icon included),
* the iOS asset catalog (`ios/Assets.xcassets`),
* the in-app logo and the desktop window icon.

CI runs this script automatically.

## Building yourself

```sh
cargo run --release                 # desktop (Linux / macOS / Windows)
NEXUS_MOBILE=1 cargo run --release  # desktop window with phone-sized UI
./scripts/build_android.sh          # -> dist/NexusWorks.apk (needs Docker)
./scripts/build_ios.sh              # -> dist/NexusWorks.ipa (needs macOS + Xcode)
```

## Project layout

| Path | What |
| --- | --- |
| `src/main.rs` | Window setup and main loop |
| `src/app.rs` | App state, actions, camera/navigation, picking, gizmos, 3D drawing |
| `src/panels.rs` | Blender-style UI: menus, header, toolbar, outliner, properties, timeline, splash, render view |
| `src/scene.rs` | Objects, primitive meshes and keyframes |
| `src/gfx.rs` | Theme colours, text, rounded shapes and vector icons |
| `assets/` | Logo, UI font (DejaVu Sans, see its licence file) |
| `android/`, `ios/` | Platform icons and the iOS `Info.plist` |
