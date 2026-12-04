#!/bin/sh
# Publishes a GitHub release that installed copies update to. Bump the
# version in Cargo.toml first.
#   ./release.sh [beautiful-disk-linux-x86_64.tar.gz] [beautiful-disk-windows-*.zip ...]
# Build the Linux tarball on Linux with ./bundle-linux.sh first. The Windows
# zips come from a manual run of the Windows workflow, which builds them with
# the POSTHOG_API_KEY repository secret.
# The Mac app, one DMG for Apple silicon and Intel, updates through Sparkle:
# appcast.xml lists the DMG, signed with the Sparkle key in the login
# keychain (account "beautifuldisk"). Linux copies download the tarball,
# which holds the beautifuldisk binary, and Windows copies the zip that
# holds beautifuldisk.exe.
set -e
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag="v$version"

# Usage analytics and feedback are built in only when the PostHog key is
# set (POSTHOG_HOST is optional). A release must never ship without them.
if [ -z "$POSTHOG_API_KEY" ]; then
    echo "POSTHOG_API_KEY is not set. Export it before releasing." >&2
    exit 1
fi
# The key is compiled in, so each binary must contain it.
has_key() {
    grep -qF "$POSTHOG_API_KEY" "$1" || {
        echo "$2 was built without POSTHOG_API_KEY. Rebuild it with the key exported." >&2
        exit 1
    }
}
for asset in "$@"; do
    bin=$(mktemp)
    case "$asset" in
        *.tar.gz) tar xzf "$asset" -O beautifuldisk > "$bin" ;;
        *.zip) unzip -p "$asset" beautifuldisk.exe > "$bin" ;;
        *) echo "Unknown release file: $asset" >&2; exit 1 ;;
    esac
    has_key "$bin" "$asset"
    rm -f "$bin"
done

./bundle.sh --dmg
# The Mac binary is universal: check the Apple silicon and Intel halves.
mac_bin="target/release/Beautiful Disk.app/Contents/MacOS/beautifuldisk"
for arch in arm64 x86_64; do
    slice=$(mktemp)
    lipo "$mac_bin" -thin $arch -output "$slice"
    has_key "$slice" "The Mac app ($arch)"
    rm -f "$slice"
done
feed=target/release/appcast
rm -rf "$feed"
mkdir -p "$feed"
cp "target/release/Beautiful Disk.dmg" "$feed/Beautiful-Disk.dmg"
target/release/sparkle-*/bin/generate_appcast --account beautifuldisk \
    --download-url-prefix "https://github.com/vkpdeveloper/beautifuldisk/releases/download/$tag/" \
    "$feed"

gh release create "$tag" "$feed/Beautiful-Disk.dmg" "$feed/appcast.xml" "$@" \
    --title "Beautiful Disk $version" --generate-notes
