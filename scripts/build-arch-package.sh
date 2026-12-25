#!/usr/bin/env bash
# Builds an Arch package of this folder, with the window and the search service, for /usr/bin.
# Arguments go to makepkg: -s installs what is missing for the build, -i installs the package.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# in target/release, so that `cargo clean` removes it, and sync programs that skip that folder skip this too
work=$root/target/release/arch
mkdir -p "$work"
# makepkg writes the version into its PKGBUILD, so it gets a copy
cp "$root/packaging/arch/PKGBUILD" "$root/packaging/arch/grackle.install" "$work/"
rm -f "$work"/grackle-*.pkg.tar*

export GRACKLE_SOURCE=$root PKGDEST=$work
# not in makepkg's own folder, which it empties every time: the next build only compiles what is new
export CARGO_TARGET_DIR=$work/cargo
unset BUILDDIR
cd "$work"
makepkg --force "$@"

package=$(command ls "$work"/grackle-*.pkg.tar* | grep -v '\.sig$')
echo
if command -v namcap >/dev/null; then
  echo "namcap looks for mistakes in the package:"
  # what it finds is for a person to judge, so it doesn't stop the script
  namcap "$work/PKGBUILD" "$package" || echo "Notice: namcap failed, so the package may not be fully checked." >&2
else
  echo "Notice: namcap isn't installed, so the package wasn't checked for mistakes." >&2
  echo "To install it: sudo pacman -S namcap" >&2
fi

echo
echo "To install it:"
echo "  sudo pacman -U $package"
