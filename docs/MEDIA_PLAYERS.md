# Checking media controls

Windbar reads transport controls from the selected Windows media session and
looks up application volume separately in the audio mixer. A working pause
button does not establish that the volume slider controls the right process.

## Test one player

1. Record the Windows build (`winver`), Windbar version and player version.
   For a web player, include the browser version. Close other media sessions.
2. Queue two non-private sample tracks with different artwork and known durations.
   Open the mini-player and compare the title, cover, elapsed time and duration
   with the player. Skip to the second track and check that the cover changes.
3. Pause from Windbar. Check that the track stays visible and elapsed time stops.
   Resume and seek to the middle. Confirm the position in the player.
4. Toggle shuffle and cycle repeat. Compare the state in both windows, then
   restore the original settings. Note which controls are absent or disabled.
5. At a comfortable volume, lower the slider slightly. Check the player's entry
   in Windows Volume Mixer and confirm that system volume stays unchanged.
   Restore the original volume.
6. Close the player and check whether the track disappears. If it stays visible,
   note whether the player is still running in the notification area.

## Compatibility report

Copy the table into [issue #6](https://github.com/newtsocute/WindShell/issues/6)
for each setup. Replace **Untested** with **Works**, **Unavailable** (missing
or disabled), or **Failed** (available but did not work). Describe any mismatch
without including account names, private titles or file paths.

| Setup or check | Result | Notes |
| --- | --- | --- |
| Windows build / Windbar version | — | |
| Player / version / browser | — | |
| Play and pause | Untested | |
| Track visibility while paused | Untested | |
| Artwork after track change | Untested | |
| Timeline and duration | Untested | |
| Seeking | Untested | |
| Repeat | Untested | |
| Shuffle | Untested | |
| Application volume | Untested | |
| Player closed | Untested | |
