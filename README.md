# HandDesk 🖐

[日本語版README](README.ja.md)

**HandDesk** is a native Windows 10/11 hand-tracking, gesture recognition, and desktop automation application built in **Rust**. It lets you control your cursor, trigger OS shortcuts, manage windows, control media, launch websites, and render real-time astral visual effects using only a standard webcam—with **no Python runtime** and **DirectML GPU acceleration**.

> **Fork notice:** This is a fork of [divik-goswami/HandDesk](https://github.com/divik-goswami/HandDesk)
> with safety and correctness fixes: gesture control starts **paused** (enable it from the UI),
> dangerous actions (shutdown/restart/logout/hibernate/sleep, kill process, custom command)
> require holding the gesture for **1.5 seconds**, URL launching no longer goes through
> `cmd /C start`, fake/approximate actions were implemented properly or removed, bundled
> binaries were removed, and license/attribution files were added. Performance figures from
> the original README (e.g. "60+ FPS") were unverified and have been removed until measured
> on real hardware.

---

## ✨ Key Features

### 1. Real-Time Hand Tracking & Smoothing
- **Native Media Foundation Capture** (`camera`): Low-latency webcam streaming via `nokhwa` with live camera device & resolution/FPS selection.
- **ONNX Runtime + DirectML** (`tracker`): Runs MediaPipe Palm Detection (`192x192`) and 21-point 3D Hand Landmark Regression (`224x224`) on your GPU via DirectML (with automatic CPU fallback).
- **ROI Re-Tracking Optimization**: Predicts hand bounding boxes from the previous frame's 21 landmarks, bypassing palm detection when hands are actively tracked.
- **One Euro Filter Smoothing** (`filter`): Real-time 3D landmark & cursor smoothing with configurable `min_cutoff` and `beta` to eliminate jitter while keeping fast movements responsive.

### 2. Gesture Recognition Engine (`gestures`)
- **Built-in Static Gestures**: `Point`, `Pinch`, `Peace` / `TwoFingers`, `ThumbsUp`, `ThumbsDown`, `OpenPalm`, `Fist`, `ThreeFingers`, `Pinky`, `ThumbPinky`, `Spider`, `OkSign`.
- **Dynamic Motion Gestures**: `SwipeLeft`, `SwipeRight`, `SwipeUp`, `SwipeDown`, plus single-hand continuous motion tracking (`ContinuousVolume`, `ContinuousScroll`, `ContinuousScrub`).
- **Custom Gesture Recorder**: Record multi-sample custom gestures directly from your webcam and match them in real time with adjustable match threshold.
- **Bimanual (Two-Hand) Tracking**:
  - **Two-Hand Pinch-to-Zoom**: Pinch with both hands and pull apart / push together to zoom or magnify the screen (`ContinuousZoom`).
  - **Bimanual Combos**: e.g., `BothOpenPalm`, `LeftFistRightPoint`, and custom left+right combinations.
  - **Velocity-Aware Double-Clap (Small Switch)**: Detects two deliberate claps in front of the camera (handling palm overlap/1-hand merge and rejecting resting/typing hands) to pause or resume gesture control.

### 3. Customizable Cursor & Mouse Control (`actions::cursor`)
- **Independent Hand Assignment**: Assign `Left`, `Right`, or `Any` hand independently for cursor tracking, cursor clutch, primary click, secondary click, and middle click.
- **Clutch Modes**: `Hold` (move cursor while holding clutch gesture) or `Toggle`.
- **Cursor Anchors & Bounds**: Configurable anchor point (`IndexTip`, etc.), cursor speed, acceleration curve, and customizable interaction box scale.
- **`(None)` / Disable Option**: Any cursor trigger or action slot can be set to `(None)` when not needed.

### 4. Gesture Mapping & Configuration Studio (`ui/studio.rs`)
Click **➕ Add Gesture / Studio** to open the 6-step configuration wizard:
1. **Action Selection**: Searchable library of about **100 actions**:
   - **Mouse & Pointer**: Move cursor, Left/Right/Double/Middle click, drag & drop, vertical/horizontal scroll, zoom in/out, screen edge/center jumps.
   - **Keyboard & Shortcuts**: Arbitrary key combinations, sequential macros, modifiers, F1–F12, Copy/Paste/Undo/Redo, Task Manager, Terminal, Clipboard History, Virtual Keyboard.
   - **Window Management**: Task View, Show Desktop, Minimize/Maximize/Restore/Close, Snap Left/Right, Center, Move to Next/Prev Monitor, Virtual Desktops.
   - **Audio & Microphone**: Volume Up/Down, Set Volume %, Mute/Unmute, Mic Mute (Win+Alt+K).
   - **Media Controls**: Play/Pause, Next/Previous Track, Seek Forward/Backward, Playback Speed, Fullscreen, Picture-in-Picture.
   - **Browser Controls**: New/Close/Reopen/Next/Previous Tab, Refresh, Address Bar, Bookmarks, History, Downloads, DevTools, Zoom.
   - **Website & Custom URL Launcher**: Launch saved websites in default/specific browser, new tab, new window, or private/incognito mode.
   - **Display & Screen**: Brightness Up/Down/Set (WMI, laptop panels), Screenshots (Full/Region/Window), Screen Recording, Magnifier zoom.
   - **System & Power**: Lock, Sleep, Hibernate, Shutdown/Restart/Logout (dangerous: 1.5s gesture hold required), Settings, Quick Settings panel (Win+A), Deep Sleep, Toggle Gesture Control.
   - **Application Controls**: Launch applications/targets (with arguments), close active app, kill process (dangerous: 1.5s hold).
   - **Developer Tools**: Open/Close Terminal, Run/Stop Code, Command Palette, Toggle Sidebar/Terminal.
2. **Hand & Gesture Assignment**: Choose Left, Right, Any, or Both hands, static/dynamic/bimanual/custom gesture.
3. **Behavior & Trigger Modes**: `OnTrigger`, `RepeatWhileHeld`, `OnRelease`, `DoubleActivation`, `ContinuousMotion`, hold duration, and cooldown.
4. **Conditions**: Profile scoping and active application window conditions.
5. **Test & Save**: Live detection preview and persistent TOML/JSON storage.

### 5. Website & Custom URL Library (`ui/website_library.rs`)
- Manage personal website shortcuts (YouTube, Spotify, ChatGPT, Gmail, GitHub, or custom URLs) with icons, categories, browser preferences, URL validation, and one-click testing.

### 6. Context-Aware Profiles & Auto-App Switching
- Built-in profiles (`General`, `Development`, `Entertainment`, `Creative`, `Gaming`, `Presentation`) plus automatic foreground window title matching (`auto_profile_switching`).

### 7. ✨ Astral FX (`ui/astral.rs`)
- Toggle **✨ Astral FX** for Instagram Reels-style hand animations rendered directly over your webcam feed:
  - Glowing stardust particle trails from fingertips
  - Rotating sacred palm mandalas / glyphs
  - Fingertip constellation webbing
  - 4 themes: *Cosmic Nebula*, *Eldritch Sorcery*, *Cyberpunk Neon*, and *Celestial Aurora*, with adjustable particle density.

### 8. System Tray, Small Switch & Absolute Switch (Game Mode)
- **Close-to-Tray** (`tray.rs`): Clicking **✕** minimizes HandDesk to the Windows System Tray with a native context menu (`Open HandDesk`, `Pause / Resume`, `Deep Sleep`, `Exit`) while gestures keep running in the background.
- **Starts Paused**: Gesture control and cursor control are off at launch; click the Paused button in the UI to enable. Optional double-clap toggle is off by default and can be enabled in Settings.
- **Absolute Switch (Deep Sleep / Game Mode)**: Stops the webcam capture and suspends ONNX inference for gaming. Wake back up anytime from the UI or system tray menu.

---

## 🎵 Instrument Mode (Theremin)

Switch the header mode to **Instrument** and enable it from the paused
button. Right-hand height controls pitch, left-hand height controls
volume, and left-hand openness controls brightness. Pinch to sound, make
a fist to mute. Scale snapping (selectable key and scale) and continuous
pitch are both available; range, volume, vibrato, and portamento live in
the Instrument settings tab. Shortcut firing and cursor control are
disabled while instrument mode is active.

## 🏗 Architecture Overview

HandDesk is organized as a modular Rust Cargo workspace:

```text
Stratum/
├── apps/
│   └── handdesk/                  # Desktop GUI app (egui/eframe, pipeline, tray, config)
│       └── src/
│           ├── app.rs             # Main eframe loop, header controls, tray & modal orchestration
│           ├── config.rs          # TOML/JSON persistence, profiles, saved websites, default rules
│           ├── main.rs            # Entry point & panic hook (crash.log)
│           ├── pipeline.rs        # Multi-threaded Camera -> Inference -> UI orchestrator
│           ├── tray.rs            # Native Win32 System Tray (Shell_NotifyIconW)
│           └── ui/
│               ├── astral.rs      # Astral FX particle, mandala & constellation renderer
│               ├── canvas.rs      # Video texture upload, skeleton & interaction box overlay
│               ├── hud.rs         # Live FPS, latency, and gesture HUD
│               ├── settings.rs    # Collapsible settings & cursor binding panel
│               ├── studio.rs      # 6-step Gesture Mapping & Configuration Studio wizard
│               └── website_library.rs # Personal URL shortcut manager
├── crates/
│   ├── camera/                    # CameraBackend trait & Windows Media Foundation (nokhwa)
│   ├── tracker/                   # Palm SSD detector, 21-point landmark estimator, ROI crop
│   ├── filter/                    # 1D/3D One Euro Filter & HandLandmarkSmoother
│   ├── gestures/                  # Geometric features, classifier, debouncer, dynamic swipes,
│   │                              # custom templates, single-hand motion & bimanual clap/zoom
│   └── actions/                   # OS automation (Win32 SendInput), cursor/clutch state machine,
│                                  # 100+ action registry, conflict detector, action dispatcher
├── models/
│   ├── palm_detection.onnx        # MediaPipe Palm SSD detector (192x192)
│   └── hand_landmark.onnx         # MediaPipe 21-point 3D landmark regressor (224x224)
├── Cargo.toml                     # Workspace manifest (panic = "unwind", LTO = "thin")
└── IMPLEMENTATION_PLAN.md         # Multi-phase architecture & design specification
```

### Multi-Threaded Pipeline
```text
Camera Thread (nokhwa)         Inference Thread (ort + DirectML)        UI Thread (egui / wgpu)
┌──────────────────────┐       ┌────────────────────────────────┐       ┌────────────────────────┐
│ Media Foundation     │Frame  │ Palm Detection / ROI Re-Track  │Payload│ Video Texture Upload   │
│ Capture Loop         ├──────>│ + 21-Point 3D Landmarks        ├──────>│ Skeleton & Astral FX   │
│ (Bounded(1) channel) │       │ + One Euro Filter              │       │ HUD, Studio & Settings │
└──────────────────────┘       │ + Gestures, Cursor & Actions   │       │ Win32 System Tray      │
                               └────────────────────────────────┘       └────────────────────────┘
```
- **Zero Frame Queueing**: Uses `bounded(1)` channels with stale-frame dropping so latency stays minimal regardless of system load.

---

## 🚀 Quick Start

### Prerequisites
- **Windows 10 or Windows 11** (x64)
- **Rust 1.75+** ([rustup.rs](https://rustup.rs))
- A working webcam
- *(Optional)* `DirectML.dll` next to the executable for GPU acceleration (falls back to CPU automatically if absent)

### Build & Run from Source

```powershell
# Clone the repository
git clone https://github.com/tatudrag0n/HandDesk.git
cd HandDesk

# Run all workspace unit & integration tests
cargo test --workspace

# Build and run in release mode
cargo run --release -p handdesk
```

To build a standalone release executable:
```powershell
cargo build --release -p handdesk
# Binary output: target\release\handdesk.exe
```

---

## 🧠 ONNX Models

Pre-packaged in `models/`:
- **`palm_detection.onnx`** (~3.9 MB): MediaPipe Palm SSD detector.
  - Input: `[1, 192, 192, 3]` `float32` NHWC (`[0.0, 1.0]`).
  - Outputs: `Identity` (box + 7 keypoint regressions) and `Identity_1` (confidence scores).
- **`hand_landmark.onnx`** (~4.1 MB): MediaPipe 21-point hand landmark regressor.
  - Input: `[1, 224, 224, 3]` `float32` NHWC (`[0.0, 1.0]`).
  - Outputs: `Identity` (21 3D screen landmarks), `Identity_1` (confidence), `Identity_2` (handedness), `Identity_3` (metric world coordinates).

---

## 📄 License

Dual-licensed under **MIT** ([LICENSE-MIT](LICENSE-MIT)) or **Apache-2.0**
([LICENSE-APACHE](LICENSE-APACHE)), at your option. Original copyright is held by
divik-goswami and HandDesk contributors; fork modifications by tatudrag0n.
The bundled ONNX models are conversions of Google MediaPipe models (Apache-2.0);
see [NOTICE](NOTICE) for attribution.
