#!/bin/sh
# Builds MiniTeacher.exe from Linux or WSL. Needs the mingw-w64 linker and:
#   rustup target add x86_64-pc-windows-gnu
set -e
cd "$(dirname "$0")"
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/mini-teacher.exe MiniTeacher.exe
ls -lh MiniTeacher.exe
