#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked -p rustytavern-cli
npm --prefix web ci
npm --prefix web run build
cd target/debug
ln -sf rustytavernd rtd
ln -sf rustytavern-cli rtcli
ln -sf rustytavern-cli rustytavern
