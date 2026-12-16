#!/bin/sh
# Install the pinned Z3 used by CI into the directory given as $1.
# Noesis itself needs no solver. See docs/ANALYSIS.md.
set -eu
dest=${1:?usage: install-z3.sh DIRECTORY}
version=5.5.0
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    name=z3-$version-arm64-osx-13.3
    sum=ee0afc8a316653cf3b81a6aeb715d69fe910b761465d2e9f0d8d42de2e6bc44b
    ;;
  *)
    echo "No pinned Z3 $version build for this platform" >&2
    exit 1
    ;;
esac
mkdir -p "$dest"
archive="$dest/$name.zip"
curl --fail --silent --show-error --location --retry 3 \
  "https://github.com/Z3Prover/z3/releases/download/z3-$version/$name.zip" -o "$archive"
echo "$sum  $archive" | shasum -a 256 --check
unzip -q -o -j "$archive" "$name/bin/z3" "$name/LICENSE.txt" -d "$dest"
rm "$archive"
"$dest/z3" -version | grep -F "Z3 version $version"
