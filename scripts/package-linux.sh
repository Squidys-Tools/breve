#!/usr/bin/env bash
# Package a built breve for Linux as a .deb, an .rpm, an Arch package and an AppImage.
#   scripts/package-linux.sh <breve binary> <version> <output folder>
# Needs nfpm (go install github.com/goreleaser/nfpm/v2/cmd/nfpm@v2.49.2), objdump, mksquashfs
# (squashfs-tools), patchelf and curl. The version is a nightly's, such as 0.1.1-nightly.20261221.58.
set -euo pipefail

if [[ $# -ne 3 ]]; then
  sed -n '2,5s/^# \{0,1\}//p' "$0" >&2
  exit 2
fi
BINARY=$(realpath "$1")
version=$2
mkdir -p "$3"
out=$(realpath "$3")
cd "$(dirname "$0")/.."

name=breve-linux-x86_64
# AppImage's own runtime, which mounts the image and starts it: a pinned release.
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# The newest glibc the binary asks for: a package for an older one would install and not start.
GLIBC=$(objdump -T "$BINARY" | grep -o 'GLIBC_2\.[0-9]*' | sort -Vu | tail -1 | cut -d_ -f2)
export BINARY GLIBC

# A nightly comes before the release it previews: dpkg and rpm sort by a `~`, pacman by a letter
# straight after the number.
pack() {
  NAME=${4:-breve} VERSION=$2 nfpm package -f packaging/linux/nfpm.yaml -p "$1" -t "$out/$name.$3"
}
pack deb "${version/-/\~}" deb
pack rpm "${version/-/\~}" rpm
# The AUR's name for a package of a ready-made program, so this one updates an install from there.
pack archlinux "${version/-/}" pkg.tar.zst breve-bin

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/breve.AppDir
install -Dm755 "$BINARY" "$app/usr/bin/breve"
install -Dm644 packaging/linux/breve.desktop "$app/usr/share/applications/breve.desktop"
sed -i 's#^Exec=/usr/bin/#Exec=#' "$app/usr/share/applications/breve.desktop"
install -Dm644 assets/app-icon/dark.png "$app/usr/share/icons/hicolor/256x256/apps/breve.png"
install -Dm644 LICENSE "$app/usr/share/licenses/breve/LICENSE"
# xkbcommon's X11 half is the one library a Wayland desktop may lack, and has to match the other.
# The rest is left to the system: PAM loads the system's modules, and the graphics driver its own.
for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  path=$(ldd "$BINARY" | awk -v name="$library" '$1 == name { print $3 }')
  [[ -n $path ]] || { echo "$library isn't installed" >&2; exit 1; }
  install -Dm644 "$path" "$app/usr/lib/$library"
  patchelf --set-rpath '$ORIGIN' "$app/usr/lib/$library"
done
patchelf --set-rpath '$ORIGIN/../lib' "$app/usr/bin/breve"
ln -s usr/bin/breve "$app/AppRun"
ln -s usr/share/applications/breve.desktop "$app/breve.desktop"
ln -s usr/share/icons/hicolor/256x256/apps/breve.png "$app/breve.png"
ln -s breve.png "$app/.DirIcon"

curl -fsSL --retry 3 -o "$work/runtime" "$RUNTIME_URL"
echo "$RUNTIME_SHA256  $work/runtime" | sha256sum -c --quiet
mksquashfs "$app" "$work/image" -root-owned -noappend -comp zstd -quiet -no-progress
cat "$work/runtime" "$work/image" > "$out/$name.AppImage"
chmod +x "$out/$name.AppImage"

ls -l "$out"
