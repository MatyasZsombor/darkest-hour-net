# Changelog

## 0.2.9
- New Saves section: your saved games, newest first, with the date in the game.
- Automatic save backups: the app keeps the last 5 versions of every save in its own
  folder, backed up when it starts, when the game closes and before Play. The game
  overwrites a save with the host's when the names match; now the old one is kept.

## 0.2.8
- Linux: Play also finds umu-run on PATH, so Lutris games start through umu and GE-Proton
  on NixOS too (no /usr/bin there; before, Play fell back to starting them in Lutris).
- NixOS: the dev shell builds and runs the app (thanks to Jonas Hinterdorfer), and the
  README explains how to run the downloaded app.

## 0.2.7
- Linux: fixes a white window instead of the game (0.2.6) on systems without 32-bit
  graphics drivers. The game now runs in Proton's WoW64 mode, on the normal 64-bit drivers.

## 0.2.6
- Linux, Lutris games: Play starts Darkest Hour.exe itself through umu and the newest
  GE-Proton (what Lutris uses), with the same Wine prefix. No GOG launcher window, no
  online runtime check on every start: about 11 s to the main menu. Lutris is used only
  when umu or GE-Proton is not installed.

## 0.2.5
- Play with Lutris: starts the game by its Lutris library id. Before, the app used the
  name from the game's config file, which can differ from the library's name, and then
  Lutris did nothing ("No game found in library").
- When the game does not start, the app shows the reason instead of "Starting...".

## 0.2.4
- App icon (window, Windows exe, Linux app menu) and version details on the Windows exe.
- Linux: "Add to app menu" button; the entry follows the app if you move the file.
- Multiplayer > Advanced: extra hosts for the Local Area screen, log file on/off, and a
  detailed log for bug reports.
- The app's version and update status moved to a new App section.

## 0.2.3
- Continuing a saved multiplayer game: players who join the lobby after the host picked
  the save now get it too (before, the host had to pick it again). The game sends the
  save file to the players by itself.
- README: what to do when someone drops out.

## 0.2.2
- Host port can be set in the app (Host port field). The Copy button and the hints then
  include the port for joining players (`IP:port`).
- The app warns when the host port is used by another program, before you start the game.
- When hosting fails in the game, a message says why and what to do (before, the game
  just stayed in the menu).
- No change to the connection itself; plays with 0.2.0 and 0.2.1.

## 0.2.1
- App update on Linux: the app now starts again by itself after updating (0.2.0 closed
  instead; starting it by hand showed it was already updated).
- If the app cannot restart after an update, it says so instead of closing.
- No change to multiplayer; 0.2.0 and 0.2.1 players can play together.

## 0.2.0
- First public release.
- Multiplayer fix (dhnet): replaces the game's DirectPlay with a simple TCP connection.
  Only the host needs one port (2300). Works over Tailscale, VPNs and home routers.
  Tested Linux and Windows in both directions.
- Joining by IP also asks the host over TCP, so it works when UDP answers get lost
  (several network adapters, VPNs, strict firewalls), and behind port forwarding.
- Display scaling with cnc-ddraw: the game renders at 1366x768 or 1600x900 and is
  scaled sharply to the full screen, so menus and text are larger.
- Darkest Hour Manager app for Windows and Linux: finds the game, switches for the fix
  and the display size, Play button, Tailscale IP, updates itself from GitHub.
