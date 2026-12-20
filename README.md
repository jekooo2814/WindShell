# WindShell

A native Windows 11 desktop companion built with Rust and Win32. **Windbar** puts system controls at the top of each display. **Desktop Launcher** keeps the desktop clear and brings your files, folders and shortcuts back with **Ctrl + Alt + D**.

[Build and run](#build-and-run) · [Keyboard shortcuts](#keyboard-shortcuts) · [Settings](#settings) · [Русская версия](README.ru.md)

![Windbar with CPU, GPU and memory meters above Desktop Launcher and its searchable grid](docs/images/launcher.png)

WindShell supports **English and Russian**. In Auto mode, it uses Russian when the Windows display language is Russian and English otherwise. The screenshots use the native renderer with sample files, media and system readings.

## Download a preview

Open [GitHub Releases](https://github.com/newtsocute/WindShell/releases), download the Windows x64 ZIP, extract it to a writable folder and run `windbar.exe`. Previews are unsigned. Each successful main build in the 0.x series gets a pre-release and a SHA-256 checksum.

## Build and run

Use Windows 11 x64, stable Rust with the MSVC toolchain, and Visual Studio 2022 Build Tools with **Desktop development with C++** and a Windows SDK that includes C++/WinRT.

```powershell
git clone https://github.com/newtsocute/WindShell.git
cd WindShell
cargo build --release --locked
.\target\release\windbar.exe
```

**On first launch**, Windbar reserves space along the top of each screen. Once it has read Explorer’s desktop list, it temporarily hides the desktop icons. Your files stay in their original locations. To try the bar with icons visible, add `--safe` to the launch command.

Right-click the bar or select the four dots to open the menu. Choose **Exit Windbar** to quit and restore the icons. If Windbar stopped unexpectedly, run `.\target\release\windbar.exe --safe` to restore them and load the built-in profile.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| **Ctrl + Alt + D** | Toggle Desktop Launcher on the display under the pointer |
| **Ctrl + Alt + Space** | Fallback if the primary shortcut was taken at startup |
| **Type a name** | Filter desktop items in the launcher |
| **Arrow keys** / **Enter** | Select and open an item |
| **Page Up** / **Page Down** | Switch launcher pages or calendar months |
| **Esc** | Close the launcher or the open panel |

The launcher also opens from the Windbar menu. It refreshes on open and every two seconds while visible. Its background uses a reduced, blurred image of the work area, held in memory until the launcher closes. The tint follows the Windows app theme.

## Inside Windbar

| Calendar and focus timer | Network and Bluetooth |
| :---: | :---: |
| <img src="docs/images/calendar.png" width="336" alt="Monthly calendar with the selected day and a 30-minute focus timer"> | <img src="docs/images/network.png" width="348" alt="Wi-Fi and Bluetooth controls, signal quality and network settings"> |

- **System meters** show CPU, GPU and memory usage as percentages or color-coded bars. Temperature readings depend on available sensors.
- **Media controls** follow the active Windows media session. Paused tracks stay visible. The volume slider controls the matched application. Seeking, shuffle, repeat and equalizer access depend on the player. [Check player compatibility](docs/MEDIA_PLAYERS.md).
- **Notifications** mirror Windows notifications with permission. Opening the panel resets the Windbar badge. Dismissing a notification also removes it from Windows.
- **Quick controls** let you choose audio devices, connect to Wi-Fi, pair Bluetooth devices and adjust supported laptop displays. Keyboard lighting and fan profiles depend on hardware and vendor software.
- **Calendar** opens from the clock. Select a focus duration or use the local countdown when Windows Focus is unavailable.

## Settings

Open **Windbar settings** from the four-dot menu. Use **Auto**, **EN** or **RU** at the bottom to preview the language. Choose **Apply** to save your changes or **Cancel** to discard them.

If the menu opens in Russian, choose **Настройки Windbar** → **EN** → **Apply**. The language is stored in `windbar.toml` as `language = "auto"`, `"en"` or `"ru"`. Older profiles default to Auto.

<img src="docs/images/settings.png" width="720" alt="Windbar settings showing the bar preview, dimensions, refresh interval and color controls">

| Tab | What you can change |
| --- | --- |
| Style | Bar height, typography, spacing, colors and refresh interval |
| Widgets | Widget visibility, order and placement |
| Clock | Date, weekday, time format and seconds |
| Metrics | Usage meters and temperature labels |
| Motion | Transition and hover timing |
| Music | Mini-player transparency, artist label and controls |
| Taskbar | Windows taskbar background transparency and icon zoom on hover |

The [default configuration](src/default.toml) is embedded in the executable. Windbar reads `windbar.toml` beside the executable or, during development, an existing profile in the project root. Your local profile is ignored by Git.

### Optional Windows taskbar effects

Both effects are off by default. Choose **Transparent** for a transparent background or set icon zoom up to 40%. Enabling either effect writes a bundled DLL beside the executable and loads it into Explorer through XAML Diagnostics. This requires a writable directory and a compatible Windows 11 taskbar layout. Disabling the effects or quitting Windbar restores the appearance. The module can remain loaded until Explorer restarts.

## Development

[Contribution guidelines](CONTRIBUTING.md) · [Versioning and releases](docs/RELEASING.md) · [Security policy](docs/SECURITY.md) · [CI runs](https://github.com/newtsocute/WindShell/actions/workflows/ci.yml)

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Run `cargo test readme_screenshots -- --ignored` to render sample screenshots at 100% and 150% scaling in `target/screenshots`.

The optional [desktop smoke test](benchmarks/smoke.ps1) starts and stops the release build and saves screenshots under `target`. Run it with the default profile on a single display. Some integration tests require a live Windows session and are skipped by default.

[Architecture](docs/ARCHITECTURE.md) · [Benchmarks](docs/BENCHMARKS.md) · [Known limitations](docs/KNOWN_ISSUES.md) · [MIT license](LICENSE)
