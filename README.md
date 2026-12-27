# Hand Theremin （手テルミン） 🎵

[日本語版README](README.ja.md)

**Hand Theremin** is a theremin-style instrument you play with a webcam, for Windows, written in Rust. Instead of classifying hand poses, it maps continuous hand height to pitch, so tracking jitter becomes small musical movement instead of misfires.

> **Fork notice:** This repository is a fork of [divik-goswami/HandDesk](https://github.com/divik-goswami/HandDesk). The original was a gesture-shortcut app; discrete gesture recognition proved too error-prone in practice, so this fork was rebuilt as an instrument-only app. Shortcut firing, cursor control, profiles, and related UI have been removed from the surface and the execution path. "Hand Theremin" is a working name; the repository is still called HandDesk.

---

## How to play

1. Extract the artifact (`handdesk-windows-x64`) and run `handdesk.exe` with the `models` folder next to it. Sound is on from launch.
2. **Right hand height controls pitch** — higher is higher. Default range is C3–C6 (three octaves) snapped to C major pentatonic, so wherever you stop is in key.
3. **Left hand height controls volume; left hand openness controls brightness.** Without a left hand, a default volume is used.
4. **Make a fist to mute** (pinching does not mute). The gate can be set to always-on, pinch-hold, or pinch-toggle.
5. The header switch turns sound on/off; "stop camera" halts capture and inference entirely (0% GPU).

If nothing sounds, the instrument panel always shows why (paused / no hand detected / fist muted / gate closed / zero volume / audio error). The 440 Hz test-tone button isolates the audio path from hand tracking.

## Recording

Press "record performance" on the instrument panel to start, press again to stop and save a WAV file. Recordings go to a `recordings` folder next to the executable, and the saved path is shown on the panel. Timbre preset and delay are included.

## Settings

The settings panel has two tabs: Instrument and Camera.

- **Instrument**: timbre preset (Theremin / Sine / Soft Lead / Reed), delay on/off and amount, scale snap on/off, scale (major / natural minor / major & minor pentatonic / chromatic) and key, pitch range, gate mode, master volume, default volume without a left hand, vibrato depth, portamento.
- **Camera**: device, capture format, mirroring, feed visibility, max hands, landmark smoothing (One Euro), skeleton appearance, close-to-tray.

## How it works

- MediaPipe palm detection and 21-point hand landmarks run on ONNX Runtime + DirectML (CPU fallback included), smoothed with a One Euro filter.
- The synth is an additive oscillator bank; each preset has its own harmonic stack, and left-hand openness scales the upper harmonics. A 0.28 s feedback delay is included.
- The audio callback only reads atomic parameters and advances oscillator state — no locks, allocation, or logging. Pitch is smoothed in the log domain (portamento).
- Recording stores the performance parameter timeline and renders it offline through the same synth into a WAV file on stop.

## Requirements

- Windows 10/11
- Webcam
- A DirectML-capable GPU helps but is not required (CPU fallback)

## Build

```powershell
cargo build --release -p handdesk
```

Keep the `models` folder next to the executable.

## License

Dual-licensed under **MIT** ([LICENSE-MIT](LICENSE-MIT)) or **Apache-2.0** ([LICENSE-APACHE](LICENSE-APACHE)). Original work by divik-goswami and HandDesk contributors; fork modifications by tatudrag0n. The bundled ONNX models are conversions of Google MediaPipe models (Apache-2.0); see [NOTICE](NOTICE) for attribution.
