{
  description = "Darkest Hour dedicated networking: DirectPlay shim, launcher, tooling";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/ebe7efa7572dcf8cac6afe2bba35317d69a76aa6";
  outputs = { nixpkgs, ... }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      mingw32 = pkgs.pkgsCross.mingw-msvcrt-i686;
      mingw64 = pkgs.pkgsCross.mingw-msvcrt-x86_64;
    in {
      # Test machine without system wine (e.g. the second laptop): wine from Nix + headless display.
      devShells.x86_64-linux.remote = pkgs.mkShell {
        packages = with pkgs; [ wineWow64Packages.stable xvfb-run xvfb xdotool imagemagick python3 gnumake ];
        shellHook = ''
          export PROJ=$PWD
          # XDG dirs stay the user's (nvim, git, rbw need their config); tools/run-game.sh
          # redirects them for wine/umu only. No wine menu entries or file associations:
          export WINEDLLOVERRIDES="winemenubuilder.exe=d"
          export WINE=$(command -v wine)
        '';
      };
      devShells.x86_64-linux.default = pkgs.mkShell {
        # System (pacman) on purpose: wine, docker, gamescope. Everything else here.
        packages = with pkgs; [
          mingw32.buildPackages.gcc   # i686-w64-mingw32-gcc / objdump
          gnumake clang-tools gdb
          xxd file binutils
          ghidra radare2
          wireshark-cli tcpdump socat nmap   # tshark, tcpdump, socat, ncat
          xvfb-run xvfb xdotool imagemagick xwininfo   # headless test display + input
          python3Packages.vncdotool                              # drive the Windows VM over VNC
          (python3.withPackages (ps: with ps; [ pefile capstone ]))
          rustup                      # app/: toolchain + windows-gnu target live in .local/
          mingw64.buildPackages.gcc   # x86_64-w64-mingw32-gcc: linker for the Windows app build
        ];
        shellHook = ''
          export PROJ=$PWD
          # XDG dirs stay the user's (nvim, git, rbw need their config); tools/run-game.sh
          # redirects them for wine/umu only. No wine menu entries or file associations:
          export WINEDLLOVERRIDES="winemenubuilder.exe=d"
          export WINEPREFIX=$PROJ/work/prefix
          export GAME_DIR="$PROJ/work/game"
          export PYTHONDONTWRITEBYTECODE=1
          export _JAVA_OPTIONS="-Duser.home=$PROJ/.local/home"
          export RUSTUP_HOME=$PROJ/.local/rustup CARGO_HOME=$PROJ/.local/cargo
          export PATH=$CARGO_HOME/bin:$PATH
          # Linux app: link with the system compiler so the binary is a plain Arch binary
          # (system glibc, dlopens the system's Wayland/X11/GL libraries).
          # On NixOS there is no /usr/bin/cc: fall back to the shell's gcc.
          if [ -x /usr/bin/cc ]; then
            export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc
          else
            export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=gcc
          fi
          # NixOS: the app dlopens Wayland/X11/GL, which are not in a global lib path there.
          if [ -e /etc/NIXOS ]; then
            export LD_LIBRARY_PATH=${pkgs.lib.makeLibraryPath (with pkgs; [
              wayland libxkbcommon libGL vulkan-loader libx11 libxcursor libxi libxrandr
            ])}:/run/opengl-driver/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
          fi
          export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
          # C code in Rust crates (ring) must use the cross compiler, not the shell's $CC
          export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
          export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=${mingw64.windows.pthreads}/lib"
        '';
      };
    };
}
