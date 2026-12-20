# Security policy

## Report a vulnerability

[Report a vulnerability privately on GitHub](https://github.com/newtsocute/WindShell/security/advisories/new). Please use this channel for suspected security issues, including unexpected access to files, notifications or Explorer.

Include the WindShell version or commit, Windows build, relevant settings, steps to reproduce, expected behavior and impact. Use sample data and remove credentials, personal file paths, network names and notification contents. Keep details private while the maintainer investigates. Use [public issues](https://github.com/newtsocute/WindShell/issues) for ordinary bugs.

## Supported builds

WindShell is in preview. Security fixes target the current main branch and subsequent builds. Older previews have no separate maintenance branch. Download packages from [WindShell releases](https://github.com/newtsocute/WindShell/releases). Preview executables are unsigned. Compare the ZIP's SHA-256 hash with the accompanying checksum to check for download corruption.

## Windows integration

Windbar runs alongside Explorer under the current user account. Its controls can change Windows settings such as volume, brightness and wireless connections. Desktop Launcher temporarily hides desktop icons and restores their previous visibility on normal exit.

Notification access is optional. Windbar keeps its notification list and seen identifiers in memory. Confirming removal in Windows affects the Windows notification center. The launcher can display personal file names and a blurred view of the desktop. Use sample data for screenshots.

Optional taskbar effects load a bundled DLL into Explorer through XAML Diagnostics. Both effects are off by default. Keep the executable and profile in a directory you control. Disabling the effects restores the normal appearance, although the module may remain loaded until Explorer restarts.

## Recovery

Use **Exit Windbar** in the four-dot menu to release the reserved desktop space. If the panel stops responding, end `windbar.exe` in Task Manager. Restart Windows Explorer if a gap remains. Launch `windbar.exe --safe` to use the built-in profile and keep desktop icons visible. Back up `windbar.toml` before editing it.
