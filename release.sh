#!/bin/sh
# Publishes a GitHub release that installed copies update to. Bump the
# version in Cargo.toml first.
#   ./release.sh [beautiful-disk-linux-x86_64.tar.gz]
# Build the Linux tarball on Linux with ./bundle-linux.sh first.
# The Mac app, one DMG for Apple silicon and Intel, updates through Sparkle:
# appcast.xml lists the DMG, signed with the Sparkle key in the login
# keychain (account "beautifuldisk"). Linux copies download the tarball,
# which holds the beautifuldisk binary.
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
if [ -n "$1" ]; then
    linux_bin=$(mktemp)
    tar xzf "$1" -O beautifuldisk > "$linux_bin"
    has_key "$linux_bin" "$1"
    rm -f "$linux_bin"
fi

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

gh release create "$tag" "$feed/Beautiful-Disk.dmg" "$feed/appcast.xml" ${1:+"$1"} \
    --title "Beautiful Disk $version" --generate-notes
