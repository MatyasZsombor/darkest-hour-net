# Darkest Hour Net

Working multiplayer for **Darkest Hour: A Hearts of Iron Game**, on Windows and Linux,
plus bigger menus and text on modern screens.

The game's multiplayer uses DirectPlay, which is broken or missing on current Windows
and on Wine/Proton, and needs every player to accept incoming connections. This project
replaces it with a simple, modern connection:

- **Only the host needs one open port** (2300). Everyone else just connects out.
- Works over **Tailscale**, other VPNs, home routers and a LAN.
- **Windows and Linux players can play together** (Lutris, Wine and Proton included).
- **Nothing in the game is changed.** Two files go next to the game, and you can remove them again.

<p align="center"><img src="docs/img/app-windows.png" width="480" alt="Darkest Hour Manager"></p>

## Download

Get the latest version from the **[Releases page](https://github.com/MatyasZsombor/darkest-hour-net/releases/latest)**:

| You use | Download |
|---|---|
| Windows | `dhmanager.exe` |
| Linux (Lutris, Wine, Proton) | `dhmanager` |

It works with the **GOG version 1.05.2** of Darkest Hour (the current one). The app
checks your game and tells you if it is a different version.

## Requirements

You need your own copy of Darkest Hour (GOG version 1.05.2). Microsoft DirectPlay is
**not** needed: this project replaces it.

**Windows:** nothing else.

**Linux:**

| What | Why | Needed? |
|---|---|---|
| **Lutris**, or **umu-launcher** with **GE-Proton** | Runs the Windows game. The app's Play button starts Lutris installs through umu and the newest GE-Proton in `~/.local/share/Steam/compatibilitytools.d` (Lutris downloads both for you; ProtonUp-Qt can also install GE-Proton). | Yes, one of these or Wine |
| **Wine** | For the game installed in a plain Wine prefix instead of Lutris. | If not using Lutris/Proton |
| **32-bit graphics drivers** | Darkest Hour is a 32-bit game. The app starts it in Proton's WoW64 mode, which works without them, but started any other way (for example from Lutris) the game stops at a white window without them. | Recommended |
| **Sound** (PipeWire or PulseAudio) | The game refuses to start without a sound device. Every normal desktop has it. | Yes |
| **xdg-desktop-portal** and **xdg-utils** | The Browse dialog, and "Open game folder" / "Open log". Part of every normal desktop. | Yes |
| **Tailscale** | Easiest way to play over the internet; the app shows your Tailscale IP. | Optional |

Package names:

| Distribution | Runner | 32-bit graphics drivers |
|---|---|---|
| Arch, EndeavourOS, Manjaro | `lutris` (or `wine`) | enable `[multilib]` in `/etc/pacman.conf`, then `lib32-mesa` plus `lib32-vulkan-intel` (Intel) or `lib32-vulkan-radeon` (AMD) |
| Debian, Ubuntu, Mint | `lutris` (or `wine`) | `sudo dpkg --add-architecture i386`, then `libgl1:i386 mesa-vulkan-drivers:i386` |
| Fedora | `lutris` (or `wine`) | `mesa-dri-drivers.i686 mesa-vulkan-drivers.i686` |

With an NVIDIA card, install the 32-bit part of the NVIDIA driver instead of the Mesa
Vulkan driver (Arch: `lib32-nvidia-utils`). On a Steam Deck everything is already there.

### NixOS

The downloaded `dhmanager` is a normal Linux program, and NixOS does not run those by
default: it has no `/lib64/ld-linux-x86-64.so.2`, and the app cannot find the Wayland,
X11 and OpenGL libraries it opens. Turn on nix-ld with those libraries in
`configuration.nix`, together with Lutris and 32-bit graphics:

```nix
programs.nix-ld.enable = true;
programs.nix-ld.libraries = with pkgs; [
  wayland libxkbcommon libGL
  libx11 libxcursor libxi libxrandr libxrender libxcb
];
hardware.graphics.enable32Bit = true;
environment.systemPackages = [ pkgs.lutris ];
```

Then run `sudo nixos-rebuild switch` and log out and back in. After that the app starts
like on any other Linux, and **Add to app menu** and the self-update work.

- On NixOS before 25.11 the X11 libraries are called `xorg.libX11`, `xorg.libXcursor`,
  `xorg.libXi`, `xorg.libXrandr`, `xorg.libXrender` and `xorg.libxcb`. Before 24.11,
  `hardware.graphics.enable32Bit` is `hardware.opengl.driSupport32Bit`.
- To try the app without changing your system: `nix run nixpkgs#steam-run -- ./dhmanager`.
  Started this way, the app menu entry it adds will not work.

## Install

1. Run the app you downloaded. There is no installer; keep the file wherever you like.
   - **Windows** may say the app is from an unknown publisher: click *More info*, then *Run anyway*.
   - **Linux**: make it runnable first (right-click > Properties > Allow executing, or `chmod +x dhmanager`).
     Then click **Add to app menu** in the app's App section, and start it from your app menu from then on.
2. The app finds Darkest Hour by itself. If not, click **Browse** and pick the folder that contains `Darkest Hour.exe`.
3. Tick **Multiplayer fix**.
4. Optional: pick a **Display** size (see below).
5. Press **Play**.

**Everyone in the game needs the fix**, and should use the same version. The app
updates itself when a new version comes out.

## Play together

**The host**
1. Multiplayer > Internet > Host.
2. Tell the others your IP address. Over the internet, the easiest way is
   [Tailscale](https://tailscale.com): everyone installs it, and you share your
   Tailscale IP. The app shows it, with a Copy button.
3. If you don't use Tailscale, forward **port 2300 (TCP)** on your router to your PC.

To host on another port, change **Host port** in the app. Players who join then type
your IP followed by the port, for example `100.64.1.2:2400` (the app's Copy button
includes it).

**Everyone else**
1. Multiplayer > Internet.
2. Type the host's IP address, then Join.

On a LAN, Multiplayer > Local Area finds games by itself.

## Bigger menus and text

The game's menus are made for 1024x768 and its text is tiny on big screens. In the
app's **Display** section:

| Choice | What you get |
|---|---|
| Original | The game as it was |
| 1366 x 768, scaled | Everything 1.4x larger (best on 1920x1080 screens) |
| 1600 x 900, scaled | 1.2x larger, more of the map visible |

The game draws at the smaller size and the picture is scaled sharply to your whole
screen (using [cnc-ddraw](https://github.com/FunkyFr3sh/cnc-ddraw)). **Alt+Enter**
switches between fullscreen and a window. **Original** puts back your previous resolution.

## Problems?

- **"Cannot host: port 2300 is already used".** Another program uses the port. The app
  warns about this before you start the game. Close that program, or choose another
  **Host port** in the app.
- **Join finds no game.** Check the IP, check that the host clicked Host first, and that
  the host's firewall allows Darkest Hour (Windows may ask the first time you host: choose Allow).
- **The app says the installed files are a different version.** Click **Update now**. All
  players should be on the same version.
- **Something else.** Click **Open log** in the app and send us `dhnet.log`
  (open an [issue](https://github.com/MatyasZsombor/darkest-hour-net/issues)).

To remove everything, click **Remove all** in the app.

## If someone drops out

The game ends the session for everyone when a player loses the connection (it says
"Connection Lost"). You continue from a save:

1. **Save often** (the host: F10 > Save), or turn on autosave in the game's options.
   Only the host's save matters.
2. Everyone goes back to the main menu (or restarts the game).
3. The host: Multiplayer > Internet > Host, and picks the save in the list on the left
   (saves are below the scenarios).
4. The others join. **The game sends them the save by itself**, which takes a few seconds.
5. Everyone picks their country again, the host presses Start.

Joining a game that is still running is not possible: the game itself does not allow it.

**Save backups.** When the host's save has the same name as one of yours, the game
replaces yours with the host's without asking. The app's **Saves** section lists your
saves (with the date in the game) and keeps a copy of the last 5 versions of each one:
it backs them up when it starts, when the game closes and before Play. To get an older
version back, click **Open backups folder**, copy the file you want into the saves
folder and rename it to `NAME.eug`. The backups are in `~/.local/share/dhmanager/save backups`
on Linux and `%APPDATA%\dhmanager\save backups` on Windows.

## Without the app

The release zip (`dhnet-<version>.zip`) has the same files and two scripts:
`install.bat` (Windows, double-click) and `install.sh` (Linux). See the `README.txt` inside.

## For developers

- `shim/`: `dhnet.dll`, our own DirectPlay 4 implementation (C, MinGW). The game finds it
  through `Darkest Hour.exe.manifest` (registration-free COM), so nothing is installed into Windows.
- `app/`: Darkest Hour Manager (Rust, egui).
- `tools/`: build and test scripts; `docs/`: research notes ([findings](docs/findings.md)) and the detailed [plan](docs/plan.md).
- Build: `nix develop -c tools/make-dist.sh` (Nix flake), or see `.github/workflows/release.yml` for plain Ubuntu.
- On NixOS the dev shell builds with Nix's gcc and sets `LD_LIBRARY_PATH`, so run the
  app from inside it: `nix develop`, then `tools/build-app.sh` and `build/app/dhmanager`.
  That binary only runs on NixOS; release builds come from CI.
- Release: bump the version in `app/Cargo.toml` and `shim/dhnet.h`, run `tools/build-app.sh`
  so `app/Cargo.lock` follows, add a `CHANGELOG.md` section, and commit all four. Then push
  a tag `vX.Y.Z`. GitHub Actions builds and publishes it, and fails if the versions differ.

The repository never contains game files.

## Credits and license

- MIT license, see [LICENSE](LICENSE).
- Display scaling: [cnc-ddraw](https://github.com/FunkyFr3sh/cnc-ddraw) by FunkyFr3sh (MIT), built from source.
- Darkest Hour is made by the Darkest Hour Team and published by Paradox Interactive.
  This project is not affiliated with them. You need your own copy of the game.
