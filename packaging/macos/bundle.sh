#!/bin/sh
# Builds RoboHelper.app for Intel and Apple silicon Macs and packs it. Needs a Mac with
# rustup and the command line tools.
set -eu
cd "$(dirname "$0")/../.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
for target in x86_64-apple-darwin aarch64-apple-darwin; do
    rustup target add "$target"
    cargo build --locked --release --target "$target" -p robo-helper
done

app=target/macos/RoboHelper.app
rm -rf target/macos
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/robohelper" \
    target/x86_64-apple-darwin/release/robohelper \
    target/aarch64-apple-darwin/release/robohelper
cp crates/robo-helper/assets/robohelper.icns "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" packaging/macos/Info.plist > "$app/Contents/Info.plist"
# An ad hoc signature: without any, Apple silicon does not run a program at all.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" target/macos/RoboHelper-macos.zip
