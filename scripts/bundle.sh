#!/usr/bin/env bash
# Builds and signs target/bundle/Flipy.app.
#
#   scripts/bundle.sh               release build for this Mac's architecture
#   scripts/bundle.sh --universal   aarch64 + x86_64, merged with lipo
#
# Quits Flipy if it's running, just before replacing the app.
# Signs with $FLIPY_SIGN_IDENTITY if set, otherwise ad-hoc (see README).
set -euo pipefail
cd "$(dirname "$0")/.."

universal=0
for arg in "$@"; do
  case "$arg" in
    --universal) universal=1 ;;
    -h | --help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

export MACOSX_DEPLOYMENT_TARGET=13.0
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app=target/bundle/Flipy.app

if ((universal)); then
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  bin=target/release/flipy-universal
  mkdir -p target/release
  lipo -create -output "$bin" \
    target/aarch64-apple-darwin/release/flipy \
    target/x86_64-apple-darwin/release/flipy
else
  cargo build --release
  bin=target/release/flipy
fi

# Replacing a running copy can leave its event tap without permission, which
# freezes the pointer. Every copy has to go, since they share one app ID.
if pkill -x -U "$(id -u)" flipy; then
  echo "Quitting Flipy, which was running. Open it again after the build."
  for _ in {1..50}; do
    pgrep -x -U "$(id -u)" flipy >/dev/null || break
    sleep 0.1
  done
  if pgrep -x -U "$(id -u)" flipy >/dev/null; then
    echo "Flipy is still running, so the app wasn't replaced. Quit it and try again." >&2
    exit 1
  fi
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/flipy"
cp packaging/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp LICENSE THIRD-PARTY-LICENSES.txt "$app/Contents/Resources/"
sed "s/__VERSION__/$version/g" packaging/Info.plist >"$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

if [[ -n "${FLIPY_SIGN_IDENTITY:-}" ]]; then
  codesign --force --options runtime --sign "$FLIPY_SIGN_IDENTITY" "$app"
else
  cat >&2 <<'EOF'

  ************************************************************************
  WARNING: FLIPY_SIGN_IDENTITY is not set, so Flipy.app is AD-HOC signed.
  macOS ties the Accessibility grant to the signature, and every ad-hoc
  rebuild has a new one: you will have to re-grant Accessibility after
  each rebuild. See "Code signing" in README.md for a stable identity.
  ************************************************************************

EOF
  codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"

echo "Built $app ($version, $(lipo -archs "$app/Contents/MacOS/flipy"))"
