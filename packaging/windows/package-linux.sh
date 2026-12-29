#!/usr/bin/env bash
# Builds the desktop app for Windows x64 on Linux: an installer and a portable zip, into $DIST
# (default: dist/). package.ps1 makes the releases, on Windows; this is for where there is none.
#
# Needs: rustup target add x86_64-pc-windows-gnu; apt install mingw-w64 nsis zip unzip
#   packaging/windows/package-linux.sh [--skip-build]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
target=x86_64-pc-windows-gnu
version=${VERSION:-$(sed -n 's/^procraft\.version=//p' android/gradle.properties)}
dist=${DIST:-$root/dist}
work=$root/target/windows-package
mkdir -p "$dist" "$work"

if [ "${1:-}" != --skip-build ]; then
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
  export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix
  export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix
  cargo build --release --locked -p procraft-desktop --target $target
fi

name=ProCraft-$version-windows-x64
stage=$work/$name
rm -rf "$stage"
mkdir -p "$stage"
x86_64-w64-mingw32-strip -o "$stage/ProCraft.exe" target/$target/release/procraft.exe
# a windowed program, and none of mingw's own libraries needed
x86_64-w64-mingw32-objdump -p "$stage/ProCraft.exe" > "$work/headers"
grep -q '^Subsystem.*00000002' "$work/headers"
if grep -E 'DLL Name: (libgcc|libstdc|libwinpthread)' "$work/headers"; then
  echo "ProCraft.exe needs mingw's libraries" >&2
  exit 1
fi
# this target takes WebView2's loader as a library beside the .exe
cp "$(find target/$target/release/build -path '*webview2-com-sys*/x64/WebView2Loader.dll' | head -1)" "$stage"
cp LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md "$stage"

# Microsoft's DirectX Shader Compiler, the one package.ps1 pins
pin() { sed -n "s/^\\\$$1 = '\(.*\)'.*/\1/p" packaging/windows/package.ps1; }
zip=$work/$(pin DxcZipName)
[ -f "$zip" ] || curl -fsSL -o "$zip" \
  "https://github.com/microsoft/DirectXShaderCompiler/releases/download/$(pin DxcRelease)/$(pin DxcZipName)"
echo "$(pin DxcSha256)  $zip" | sha256sum -c
rm -rf "$work/dxc"
# (its paths are written with backslashes, which unzip warns of)
unzip -q "$zip" -d "$work/dxc" || [ $? -eq 1 ]
cp "$work"/dxc/bin/x64/{dxcompiler,dxil}.dll "$stage"
for licence in LICENSE-LLVM.txt LICENCE-MIT.txt LICENSE-MS.txt; do
  cp "$work/dxc/$licence" "$stage/DXC-$licence"
done

(cd "$stage" && for f in *; do echo "Delete \"\$INSTDIR\\$f\""; done) > "$work/files.nsh"
makensis -V2 -DVERSION="$version" -DSTAGE="$stage" -DFILES="$work/files.nsh" \
  -DICON="$root/assets/app-icon/procraft.ico" -DOUT="$dist/ProCraft-Setup.exe" packaging/windows/procraft.nsi
rm -f "$dist/$name-portable.zip"
(cd "$work" && zip -qr "$dist/$name-portable.zip" "$name")
ls -l "$dist"
