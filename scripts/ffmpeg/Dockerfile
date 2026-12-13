# Toolchain of the slim FFmpeg of Raidtech Clipper: cross-compiles win64 DLLs with
# MinGW-w64 (win32 thread model: no libwinpthread-1.dll to ship). No source in the
# image: scripts/build-ffmpeg.ps1 mounts the pinned archives and runs build.sh.
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        gcc-mingw-w64-x86-64-win32 binutils-mingw-w64-x86-64 mingw-w64-x86-64-dev \
        gcc libc6-dev make nasm meson ninja-build pkg-config xz-utils zip ca-certificates \
    && rm -rf /var/lib/apt/lists/*
