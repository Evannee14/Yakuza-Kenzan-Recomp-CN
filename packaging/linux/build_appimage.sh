#!/usr/bin/env bash
# Builds Kenzan-x86_64.AppImage: the launcher, the engine, the three game modules (30/60/120),
# the patched EBOOTs, 7-Zip, and every library they load -- glibc included, started through the
# bundle's own ld-linux so the host's glibc version does not matter. The GPU stack (libGL/libEGL/
# libvulkan and the drivers) is the host's.
#   nix-shell packaging/linux/shell.nix --run 'bash packaging/linux/build_appimage.sh'
set -euo pipefail
D=$(cd "$(dirname "$0")/../.." && pwd)
W=$D/work
OUT=$W/appimage
APP=$OUT/AppDir
rm -rf "$APP"; mkdir -p "$APP/usr/bin" "$APP/usr/lib" "$APP/usr/libexec" "$APP/usr/share/kenzan" "$APP/usr/share/licenses"

echo "== launcher"
( cd "$D/launcher" && cargo build --release 2>&1 | tail -1 )
cp "$D/launcher/target/release/kenzan-launcher" "$APP/usr/bin/"

echo "== engine, modules, executables"
cp "$W/build/KenzanRecomp" "$APP/usr/bin/"
for m in libInfamous2Game.so libInfamous2Game_60.so libInfamous2Game_120.so; do cp "$W/build/$m" "$APP/usr/share/kenzan/"; done
cp "$W/EBOOT_60.elf" "$W/EBOOT_120.elf" "$APP/usr/share/kenzan/"
# shaders translated before release (tools/make_shader_seed.py; engine PS3RECOMP_VK_SHADER_SEED)
# the Japanese original (launcher lang.rs: the Home page's language switch): its executables and
# game modules (work/jp, lifted from the BLJM60064 EBOOT with Pakundo's JP-hash FPS patches)
# (only in the Japanese edition, Kenzan-Japanese-x86_64.AppImage: staged here, added at the end)
JPS=$OUT/japanese-stage; rm -rf "$JPS"; mkdir -p "$JPS"
for f in EBOOT.elf EBOOT_60.elf EBOOT_120.elf build/libInfamous2Game.so build/libInfamous2Game_60.so build/libInfamous2Game_120.so; do
  cp "$W/jp/$f" "$JPS/" || { echo "missing $W/jp/$f"; exit 1; }
done
[ -f "$W/shader_seed/seed.lst" ] && cp -r "$W/shader_seed" "$APP/usr/share/kenzan/shader_seed"
SEVEN=$(command -v 7zz); cp "$SEVEN" "$APP/usr/libexec/7zz"

echo "== libraries"
# the libraries the programs link, plus the ones SDL (and sdl2-compat -> SDL3) and the launcher's
# window code dlopen at run time
DLOPEN="libSDL3.so.0 libX11.so.6 libX11-xcb.so.1 libxcb.so.1 libXext.so.6 libXcursor.so.1 libXi.so.6 libXrandr.so.2
        libXfixes.so.3 libXrender.so.1 libXss.so.1 libXinerama.so.1 libxkbcommon.so.0 libwayland-client.so.0
        libwayland-cursor.so.0 libwayland-egl.so.1 libdecor-0.so.0 libpulse.so.0 libasound.so.2 libdbus-1.so.3"
# the host's own: graphics drivers and their loaders
SKIP='^(libGL\.|libEGL\.|libGLX|libGLdispatch|libGLES|libvulkan\.|libdrm|libgbm|libnvidia|linux-vdso|ld-linux)'
find_lib() {   # a library by soname, from the nix-shell's LD_LIBRARY_PATH
  local IFS=:; for d in $LD_LIBRARY_PATH; do [ -e "$d/$1" ] && { readlink -f "$d/$1"; return; }; done
}
declare -A seen
add_with_deps() {   # $1 = a file; copies every library it needs (ldd resolves through the nix paths)
  ldd "$1" 2>/dev/null | awk '/=> \// {print $1, $3}' | while read -r name path; do
    name=${name##*/}
    [[ $name =~ $SKIP ]] && continue
    [ -e "$APP/usr/lib/$name" ] && continue
    cp -L "$path" "$APP/usr/lib/$name"
  done
}
for f in "$APP/usr/bin/KenzanRecomp" "$APP/usr/bin/kenzan-launcher" "$APP/usr/libexec/7zz"; do add_with_deps "$f"; done
for so in $DLOPEN; do
  p=$(find_lib "$so") || true
  if [ -z "${p:-}" ]; then echo "   (not found, skipped: $so)"; continue; fi
  [ -e "$APP/usr/lib/$so" ] || cp -L "$p" "$APP/usr/lib/$so"
  add_with_deps "$p"
done
# a second pass: dependencies of the dlopen'd libraries' own dependencies
for f in "$APP"/usr/lib/*.so*; do add_with_deps "$f"; done
# the dynamic loader that goes with this glibc
LDSO=$(ldd "$APP/usr/bin/KenzanRecomp" | awk '/ld-linux-x86-64/ {print $1}')
cp -L "$LDSO" "$APP/usr/lib/ld-linux-x86-64.so.2"
chmod +x "$APP/usr/lib/ld-linux-x86-64.so.2"
echo "   $(ls "$APP/usr/lib" | wc -l) libraries"
# GL/EGL and Vulkan loaders for systems that keep none in the usual folders (NixOS: libglvnd and
# vulkan-loader live in the nix store). Vendor-neutral dispatchers only -- the drivers stay the host's
# (nixpkgs' builds look for them in /run/opengl-driver/share, /etc and /usr/share). AppRun puts them
# on the path only when the host has no libEGL.so.1 / libvulkan.so.1 of its own.
FB="$APP/usr/lib/fallback"; mkdir -p "$FB"
GLVND=$(nix-build '<nixpkgs>' -A libglvnd --no-out-link)
VKL=$(nix-build '<nixpkgs>' -A vulkan-loader --no-out-link)
for l in libEGL.so.1 libGL.so.1 libGLX.so.0 libGLdispatch.so.0 libOpenGL.so.0 libGLESv2.so.2; do cp -L "$GLVND/lib/$l" "$FB/$l"; done
cp -L "$VKL/lib/libvulkan.so.1" "$FB/libvulkan.so.1"
for f in "$FB"/*.so*; do add_with_deps "$f"; done
# libxkbcommon: the host's when it has one (Steam Deck fix by nnnns75, github.com/nnnns75/fix-kenzan-steamdeck):
# winit dlopens the host's libxkbcommon-x11, and pairing it with the bundle's libxkbcommon crashes
# (xkb_state_update_derived). The bundle's copy waits in usr/lib/host-first, after the host's folders.
mkdir -p "$APP/usr/lib/host-first"
[ -e "$APP/usr/lib/libxkbcommon.so.0" ] && mv "$APP/usr/lib/libxkbcommon.so.0" "$APP/usr/lib/host-first/"

# glibc and libstdc++ in folders of their own, with their versions: AppRun uses the host's when they are as new
# or newer (the host's GPU drivers are built for them: Fedora 45's Mesa wants GLIBC_2.44, and the bundle's older
# libm/libstdc++ ahead of the host's left Vulkan with no device), and the bundle's otherwise.
mkdir -p "$APP/usr/lib/glibc" "$APP/usr/lib/cxx"
for n in ld-linux-x86-64.so.2 libc.so.6 libm.so.6 libmvec.so.1 libdl.so.2 librt.so.1 libpthread.so.0 libresolv.so.2 \
         libutil.so.1 libanl.so.1 libnsl.so.1 libBrokenLocale.so.1 libc_malloc_debug.so.0 libnss_*.so.2; do
  for f in "$APP"/usr/lib/$n; do [ -e "$f" ] && mv "$f" "$APP/usr/lib/glibc/"; done
done
for n in libstdc++.so.6 libgcc_s.so.1; do [ -e "$APP/usr/lib/$n" ] && mv "$APP/usr/lib/$n" "$APP/usr/lib/cxx/"; done
grep -ao 'GLIBC_2\.[0-9]*' "$APP/usr/lib/glibc/libc.so.6" | sort -uV | tail -1 | sed 's/GLIBC_//' > "$APP/usr/lib/glibc/VERSION"
grep -ao 'GLIBCXX_3\.4\.[0-9]*' "$APP/usr/lib/cxx/libstdc++.so.6" | sort -uV | tail -1 | sed 's/GLIBCXX_//' > "$APP/usr/lib/cxx/VERSION"
echo "   glibc $(cat "$APP/usr/lib/glibc/VERSION"), libstdc++ $(cat "$APP/usr/lib/cxx/VERSION") (the host's when as new or newer)"

echo "== launchers"
cat > "$APP/AppRun" <<'EOF'
#!/bin/bash
# Everything runs through one ld-linux (the bundle's, or the host's when its glibc is as new or newer)
# with the bundle's libraries first and the host's library folders after them (GPU drivers, GL/Vulkan loaders).
HERE=$(dirname "$(readlink -f "$0")")
export KZ_APPDIR="$HERE"
HOST=/usr/lib/x86_64-linux-gnu:/lib/x86_64-linux-gnu:/usr/lib64:/lib64:/usr/lib:/lib:/run/opengl-driver/lib
# glibc and libstdc++: the host's when they are as new as the bundle's or newer (its GPU drivers are built
# for them; older copies ahead of them leave Vulkan with no device), the bundle's otherwise. The host's
# ld-linux must sit next to its libc (NixOS's /lib64 one is nix-ld's stub). KZ_GLIBC=bundle|host forces it.
ver_ge() { [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$2" ]; }
KZ_LDSO="$HERE/usr/lib/glibc/ld-linux-x86-64.so.2"; LIBC_DIRS="$HERE/usr/lib/glibc:$HERE/usr/lib/cxx:"
if [ "${KZ_GLIBC:-}" != bundle ]; then
  for d in ${HOST//:/ }; do
    [ -e "$d/libc.so.6" ] && [ -e "$d/ld-linux-x86-64.so.2" ] || continue
    hv=$(grep -ao 'GLIBC_2\.[0-9]*' "$d/libc.so.6" | sort -uV | tail -1); hv=${hv#GLIBC_}
    if [ "${KZ_GLIBC:-}" = host ] || { [ -n "$hv" ] && ver_ge "$hv" "$(cat "$HERE/usr/lib/glibc/VERSION")"; }; then
      KZ_LDSO="$d/ld-linux-x86-64.so.2"; LIBC_DIRS="$HERE/usr/lib/cxx:"
      for e in ${HOST//:/ }; do   # libstdc++: the host's too, when as new or newer
        [ -e "$e/libstdc++.so.6" ] || continue
        cv=$(grep -ao 'GLIBCXX_3\.4\.[0-9]*' "$e/libstdc++.so.6" | sort -uV | tail -1); cv=${cv#GLIBCXX_}
        [ -n "$cv" ] && ver_ge "$cv" "$(cat "$HERE/usr/lib/cxx/VERSION")" && LIBC_DIRS=""
        break
      done
    fi
    break
  done
fi
export KZ_LDSO
export KZ_LIBPATH="$LIBC_DIRS$HERE/usr/lib:$HOST"
# no GL/EGL or Vulkan loader of the host's (NixOS): the bundle's (usr/lib/fallback), after the host's
has() { local IFS=:; for d in $HOST; do [ -e "$d/$1" ] && return 0; done; return 1; }
if ! has libEGL.so.1 || ! has libvulkan.so.1; then export KZ_LIBPATH="$KZ_LIBPATH:$HERE/usr/lib/fallback"; fi
# Steam Deck / SteamOS fixes by nnnns75 (github.com/nnnns75/fix-kenzan-steamdeck):
# libxkbcommon: libxkbcommon-x11 is the host's (winit dlopens it), so libxkbcommon must be the host's
# too. The launcher always takes the host's (the bundle's, usr/lib/host-first, only when the host has
# none); the game takes it only when it is recent enough for the bundle's SDL3 (V_1.10.0).
LAUNCHER_LIBPATH="$KZ_LIBPATH:$HERE/usr/lib/host-first"
host_xkb=""
for d in ${HOST//:/ }; do [ -e "$d/libxkbcommon.so.0" ] && { host_xkb="$d/libxkbcommon.so.0"; break; }; done
if [ -n "$host_xkb" ] && grep -aq "V_1.10.0" "$host_xkb"; then
  export KZ_LIBPATH="$LAUNCHER_LIBPATH"
else
  export KZ_LIBPATH="$HERE/usr/lib/host-first:$KZ_LIBPATH"
fi
# the bundle's libX11/libxkbcommon look for their data under /nix/store: the host's
[ -z "${XLOCALEDIR:-}" ] && [ -d /usr/share/X11/locale ] && export XLOCALEDIR=/usr/share/X11/locale
[ -z "${XKB_CONFIG_ROOT:-}" ] && [ -d /usr/share/X11/xkb ] && export XKB_CONFIG_ROOT=/usr/share/X11/xkb
# the bundle's SDL3 looks for the Vulkan loader under /nix/store: without this the game window fails
# ("SDL_CreateWindow failed: Failed loading /nix/store/.../libvulkan.so.1") -> sound, no picture
[ -z "${SDL_VULKAN_LIBRARY:-}" ] && export SDL_VULKAN_LIBRARY=libvulkan.so.1
export PATH="$HERE/usr/bin:$PATH"
exec "$KZ_LDSO" --library-path "$LAUNCHER_LIBPATH" "$HERE/usr/bin/kenzan-launcher" "$@"
EOF
cat > "$APP/usr/bin/7zz" <<'EOF'
#!/bin/bash
exec "$KZ_LDSO" --library-path "$KZ_LIBPATH" "$KZ_APPDIR/usr/libexec/7zz" "$@"
EOF
chmod +x "$APP/AppRun" "$APP/usr/bin/7zz"

echo "== desktop entry, icon, licenses"
cat > "$APP/kenzan.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Ryu ga Gotoku Kenzan! (PC port)
Comment=Launcher and settings for the Ryu ga Gotoku Kenzan! PC port
Exec=kenzan-launcher
Icon=kenzan
Categories=Game;
Terminal=false
EOF
cp "$D/packaging/linux/kenzan.png" "$APP/kenzan.png"
ln -sf kenzan.png "$APP/.DirIcon"
cp "$D/launcher/assets/OFL-ShipporiMincho.txt" "$APP/usr/share/licenses/"
cp "$D/launcher/assets/OFL-NotoSerifSC.txt" "$APP/usr/share/licenses/"

echo "== AppImage"
RUNTIME=$OUT/runtime-x86_64
[ -s "$RUNTIME" ] || curl -sSL -o "$RUNTIME" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
pack() {   # <AppImage name>
  rm -f "$OUT/kenzan.squashfs" "$OUT/$1"
  mksquashfs "$APP" "$OUT/kenzan.squashfs" -root-owned -noappend -comp zstd -Xcompression-level 15 -quiet
  cat "$RUNTIME" "$OUT/kenzan.squashfs" > "$OUT/$1"
  chmod +x "$OUT/$1"
  rm -f "$OUT/kenzan.squashfs"
  ls -la "$OUT/$1"
}
rm -rf "$APP/usr/share/kenzan/japanese"
pack Kenzan-x86_64.AppImage
mv "$JPS" "$APP/usr/share/kenzan/japanese"
pack Kenzan-Japanese-x86_64.AppImage
