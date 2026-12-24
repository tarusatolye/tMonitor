#!/bin/sh
# Mac paketi: izinler imzalı uygulama kimliğine bağlandığı için deneme .app olarak çalışır.
set -e
cd "$(dirname "$0")"
cargo build --release
A="tMonitor Pano Deneme.app"
rm -rf "$A"; mkdir -p "$A/Contents/MacOS"
cp Info.plist "$A/Contents/"; cp target/release/pano-deneme "$A/Contents/MacOS/"
codesign --force --options runtime --timestamp --sign "Developer ID Application: EMRE YILDIRIM (UQYJQL787C)" "$A"
codesign --verify --strict "$A" && echo "hazır: $A"
