# Plan

## Status (2026-12-02)
- [x] Environment, copies, toolchain (docs/environment.md)
- [x] Exe identified, DirectPlay version and creation path verified (docs/findings.md)
- [x] Stage 0: `dhnet.dll` logging proxy, loaded through reg-free COM, game runs with it
- [x] Two-instance host/join trace (headless, one machine): works with stock DirectPlay; `tools/test-lan.sh`
- [x] Display: scaling options (cnc-ddraw, 1366x768 / 1600x900, in the app since 0.2.0)
- [x] Stage 1: own DirectPlay transport (net mode), one machine verified
- [x] Stage 1: cross-machine test over Tailscale (second laptop, `tools/test-remote.sh`)
- [x] Stage 1: Proton/umu run (mixed Proton host + Wine client)
- [x] Windows run (VM): both directions Windows <-> Linux (findings: Windows)
- [x] install.bat / install.ps1 run on Windows (2026-12-02)
- [x] Release zip: `tools/make-dist.sh` -> dist/dhnet-<v>.zip (dll, manifest, dhnet.ini, install.sh/.bat, README)
- [ ] Launcher: probably unnecessary for play (Lutris starts the exe and picks up the overlay; settings live in dhnet.ini). Revisit for save backup / headless host.

## Delivery mechanism (decided from the evidence)
The game obtains DirectPlay only via `CoCreateInstance(CLSID_DirectPlay /
CLSID_DirectPlayLobby)`. We hook that without touching the exe or the registry:

- `Darkest Hour.exe.manifest` (external manifest; the exe has none embedded)
  declares `dhnet.dll` as the in-proc server for both CLSIDs.
- `dhnet.dll` is a 32-bit MinGW DLL exporting `DllGetClassObject`.
- Toggling off = delete those two files. No registry, no exe patch, same
  payload on Windows and Wine.
- To verify on Windows: external manifests are honoured when no embedded
  manifest exists; Windows may cache activation contexts (touch the exe or
  clear the cache if a change isn't picked up).
- Fallback if reg-free COM fails somewhere: per-user registration under
  `HKCU\Software\Classes\CLSID` (no admin needed), written and removed by the launcher.

## Stage 1: shim design
Two possible depths, chosen by evidence from the two-instance trace:

**1a. Transport-only replacement (preferred; confirmed by the trace: the game only
needs ordered, reliable delivery of small opaque messages plus the player list).**
Key property: clients make ONE outbound connection; the host never connects back. Keep the game's API usage as is
and implement IDirectPlay4A ourselves for the subset the game calls
(EnumConnections, InitializeConnection, EnumSessions, Open, Close,
CreatePlayer, DestroyPlayer, EnumPlayers, GetPlayerName/Data, Send/SendEx,
Receive, GetMessageCount, Get/SetSessionDesc, and the system messages
DPSYS_CREATEPLAYERORGROUP, DPSYS_DESTROYPLAYERORGROUP, DPSYS_SESSIONLOST,
DPSYS_HOST). Everything else returns DPERR_UNSUPPORTED and is logged.
- Session model: host is authoritative for the player list and DPIDs; clients
  connect over **one TCP connection to the host** (guaranteed messages)
  plus optional UDP for non-guaranteed sends. Default port 47624 configurable.
- Discovery: `EnumSessions` sends a UDP query to the configured host list
  (from `launcher.toml` or `DHNET_HOSTS`) instead of LAN broadcast, so it
  works over Tailscale and through a relay. Broadcast is kept as an option.
- Relay mode: the host and clients connect outward to a small relay server
  (`server/`), which forwards frames by session. That gives no port forwarding
  and a server address instead of raw IPs.
- Message events: signal the event passed to CreatePlayer when messages queue
  (the game uses it), and keep the Receive queue semantics (DPRECEIVE_ALL,
  PEEK, TOPLAYER/FROMPLAYER, DPERR_BUFFERTOOSMALL with the required size).
- Wire format: length-prefixed frames {type, from, to, flags, payload}. The
  game payload is opaque to us at this stage.
- Lobby object: only `CreateCompoundAddress` is used; implement it locally
  (pack/unpack the address so InitializeConnection can read the host).

**1b. Keep the native dplayx and only fix its transport** (wrapping
dpwsockx). Rejected for now: native DirectPlay's TCP/IP SP uses dynamic port
ranges, broadcast discovery and embeds the sender's local IP in its packets,
which is exactly what breaks over NAT and Tailscale. Our own implementation
avoids all of it.

## Stage 2: join sync (after stage 1) - result 2026-11-30
The game already transfers saves to players in the lobby (findings: "Saved games and
rejoin"); continuing after a drop = host loads the save, everyone joins. dhnet 0.2.3 fixes
late joiners (replays the host's pick). Join-in-progress would need game code changes: not planned.

Original plan:
Find how the game transfers the save/state at game start, from the Send/Receive
payloads in the trace (hypothesis: the host sends a save checksum and each
client loads its local file, i.e. lockstep with no state transfer). If so:
the shim can ship the host's save file to joining clients before the game asks
for it (side channel in our protocol), placed where the game expects it.

## Stage 3: headless host
Depends on stage 1/2 findings. Options: run the host instance under Xvfb (already
works for tests), with no window and sound off, driven by scripted input; or a
standalone relay/lobby server around ordinary game hosts.

## Display (priority QoL, next after the two-instance trace)
1. Run the game at a comfortable size (e.g. 1280x720 or 1366x768, custom
   preset 6) and upscale: gamescope (`-w 1280 -h 720 -W 1920 -H 1080 -S fit`
   or `-F fsr`), Wine virtual desktop, Proton fullscreen scaling. Compare
   screenshots for sharpness and aspect.
2. Check whether the user's "~1210" resolution is a custom setting.
3. Exe/data patching only if 1-2 fail.
Note: windowed mode needs a 16-bit desktop (findings). Under gamescope the
game runs fullscreen in its own nested X server, so this matters less.

## Test harness
`tools/run-game.sh NAME` starts one instance in a private Xvfb with the shim,
logs in `logs/NAME/`. Next: `tools/test-lan.sh` (two prefixes/game dirs via
btrfs reflinks, two displays, scripted clicks for host/join, collect both
dhnet logs).

## Stage 1 as built (protocol v1)
- Port: TCP+UDP `DHNET_PORT` (default 2300) on the host only. Clients need no inbound ports.
- UDP: `DHN1` magic, ENUM_REQ {app guid} -> ENUM_REPLY {tcp port, session}. Targets:
  the IP typed in Internet mode, else broadcast + 127.0.0.1 + `DHNET_HOSTS`.
- TCP frames: u32 len, u8 type: JOIN, WELCOME {session, players}, REFUSE {hr},
  PLAYER_ADD, PLAYER_DEL, DATA {from, to, flags, payload}, SESSDESC.
- Host relays everything; DPIDs are random per player (never 0/1).
- Env: DHNET_MODE (net|proxy|fail), DHNET_PORT, DHNET_HOSTS, DHNET_TRACE (1 = log data, 2 = every call), DHNET_LOG.

## App (Darkest Hour Manager) - started 2026-11-30
- [x] v0.2.0: detect game (Lutris, Wine prefixes, GOG registry/folders, Browse), version
      check, multiplayer fix on/off, display 1366x768 / 1600x900 / original,
      fullscreen/window, Play (Lutris or exe), Tailscale IP + copy, open folder/log,
      update outdated files, remove all. Tested on Linux (Xvfb) and Windows (VM).
- [x] Warn when the host port is busy (app test-binds TCP+UDP while the game is closed;
      the shim shows a message box when Host fails) + host port setting (0.2.2)
- [x] Linux desktop entry / icon; Windows icon + version resource (0.2.4)
- [x] dhnet.ini settings: Multiplayer > Advanced (0.2.4)
- [x] Saves section: list with in-game date, automatic backups, last 5 versions each (0.2.9)
- [ ] Later: host/server (stage 3)
