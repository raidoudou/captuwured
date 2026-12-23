#!/usr/bin/env bash
# Builds the slim FFmpeg of Captuwured: win64 shared DLLs under the LGPL v2.1 or
# later, with only what the app uses. Runs inside the image of scripts/ffmpeg/Dockerfile,
# started by scripts/build-ffmpeg.ps1 with:
#   /src     the archives of scripts/ffmpeg/sources.txt, already checked (read-only)
#   /recipe  scripts/ffmpeg (read-only)
#   /out     where the archive and the sources bundle are written
#
# What the app uses, and why:
# - encoders hevc_amf, h264_amf, av1_amf (clips), aac (audio tracks), mjpeg (thumbnails),
#   mpeg4 (test clips of the test suites only: tiny, no external library);
# - the same three codecs on the other cards: *_nvenc (NVIDIA; its driver is loaded when it is
#   there, only the headers are built in) and *_mf (Media Foundation, the encoder of Windows for
#   every card, Intel's first; mfplat.dll is loaded when it is there);
# - decoders h264, hevc, libdav1d (AV1), aac, mpeg4: thumbnails, and the editor later;
#   d3d11va hardware decoding of the same, for the editor and the shared copy (Plans 5, 6);
# - png decoder and demuxers (thumbnails of screenshots; needs zlib, built static), mjpeg
#   decoder (the thumbnail tests read the JPEG thumbnails back);
# - mov demuxer and mp4 muxer, file protocol, the parsers of these codecs, all bitstream
#   filters (no external library);
# - the other export formats of the editor (Plan 9): matroska and webm muxers, libopus
#   encoder (the audio of a WebM; Opus built static), gif encoder and muxer with the fps,
#   palettegen and paletteuse filters (animated GIF), libwebp encoder with the webp and
#   image2 muxers (screenshots as WebP or JPEG; libwebp and its libsharpyuv built static);
# - a few filters for the editor (Plan 5): cut, crop, scale, volume, mix, and the blurred
#   background of the vertical format (split, avgblur, overlay, setsar). avgblur (MIT),
#   applied twice, stands in for boxblur, which needs --enable-gpl;
# - the post-processing filters (Plan 13), all LGPL and without external library: the
#   looks (exposure, colorlevels, huesaturation, vibrance, colortemperature, cas, vignette,
#   noise; eq needs --enable-gpl and is not used), fade, ebur128 (loudness measure; its
#   true peak uses swresample) and atempo (speed without pitch change).
# Nothing else is autodetected (--disable-autodetect): the DLLs depend only on Windows
# system DLLs, which the end of this script checks.
set -euo pipefail

HOST=x86_64-w64-mingw32
CC=$HOST-gcc-win32
DEPS=/opt/deps
PREFIX=/opt/ffmpeg
WORK=/tmp/work
FFMPEG_COMMIT=0cad0744d7b8346c4100412f72cf338f814862d9
FFMPEG_VERSION=n9.1-34-g0cad0744d7
DAV1D_VERSION=1.5.5
ZLIB_VERSION=1.3.2
OPUS_VERSION=1.5.2
WEBP_VERSION=1.5.0
AMF_VERSION=v1.5.3
# The oldest the drivers of the users must know: 12.1 is that of the NVIDIA driver 531.61 (2023).
NVCODEC_VERSION=12.1.14.0
NAME=raidtech-ffmpeg-$FFMPEG_VERSION-win64-lgpl-shared-slim-r2
# Fixed dates and no PE timestamps: two builds of the same recipe give the same files.
export SOURCE_DATE_EPOCH=1765584000
JOBS=$(nproc)

mkdir -p "$WORK" "$DEPS/include" /out
cd "$WORK"

echo "== AMF headers $AMF_VERSION"
tar -xzf "/src/AMF-headers-$AMF_VERSION.tar.gz"
cp -r "amf-headers-$AMF_VERSION/AMF" "$DEPS/include/"

echo "== NVENC headers $NVCODEC_VERSION"
tar -xzf "/src/nv-codec-headers-$NVCODEC_VERSION.tar.gz"
make -C "nv-codec-headers-$NVCODEC_VERSION" install PREFIX="$DEPS"

echo "== zlib $ZLIB_VERSION (static)"
tar -xzf "/src/zlib-$ZLIB_VERSION.tar.gz"
make -C "zlib-$ZLIB_VERSION" -f win32/Makefile.gcc -j"$JOBS" \
    PREFIX="$HOST-" CC="$CC" libz.a
make -C "zlib-$ZLIB_VERSION" -f win32/Makefile.gcc install \
    PREFIX="$HOST-" CC="$CC" SHARED_MODE=0 \
    BINARY_PATH="$DEPS/bin" INCLUDE_PATH="$DEPS/include" LIBRARY_PATH="$DEPS/lib"

echo "== dav1d $DAV1D_VERSION (static)"
tar -xJf "/src/dav1d-$DAV1D_VERSION.tar.xz"
cat > cross.meson <<EOF
[binaries]
c = '$CC'
ar = '$HOST-ar'
strip = '$HOST-strip'
windres = '$HOST-windres'
pkg-config = 'pkg-config'

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF
meson setup dav1d-build "dav1d-$DAV1D_VERSION" \
    --cross-file cross.meson --prefix "$DEPS" --libdir lib \
    --buildtype release --default-library static \
    -Denable_tools=false -Denable_tests=false -Denable_examples=false
ninja -C dav1d-build install

echo "== Opus $OPUS_VERSION (static)"
tar -xzf "/src/opus-$OPUS_VERSION.tar.gz"
(cd "opus-$OPUS_VERSION" \
    && ./configure --host="$HOST" CC="$CC" --prefix="$DEPS" --enable-static --disable-shared \
        --disable-doc --disable-extra-programs \
    && make -j"$JOBS" \
    && make install)

echo "== libwebp $WEBP_VERSION (static)"
tar -xzf "/src/libwebp-$WEBP_VERSION.tar.gz"
# Only the encoder library and libsharpyuv, which it needs: no mux or demux library, and
# none of the command-line tools (make in sharpyuv/ and src/ only).
(cd "libwebp-$WEBP_VERSION" \
    && ./configure --host="$HOST" CC="$CC" --prefix="$DEPS" --enable-static --disable-shared \
        --disable-libwebpdemux --disable-libwebpmux \
    && make -C sharpyuv -j"$JOBS" \
    && make -C sharpyuv install \
    && make -C src -j"$JOBS" \
    && make -C src install)

echo "== FFmpeg $FFMPEG_VERSION"
tar -xzf "/src/ffmpeg-$FFMPEG_COMMIT.tar.gz"
cd "FFmpeg-$FFMPEG_COMMIT"
# The archive has no .git: the version the libraries report.
echo "$FFMPEG_VERSION" > VERSION
export PKG_CONFIG_LIBDIR="$DEPS/lib/pkgconfig"
./configure \
    --prefix="$PREFIX" \
    --target-os=mingw32 --arch=x86_64 --cross-prefix="$HOST-" --cc="$CC" \
    --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$DEPS/include" \
    --extra-ldflags="-L$DEPS/lib -static-libgcc -Wl,--no-insert-timestamp" \
    --enable-shared --disable-static \
    --disable-autodetect --disable-everything \
    --disable-programs --disable-doc --disable-avdevice --disable-network --disable-debug \
    --enable-w32threads --enable-zlib --enable-amf --enable-d3d11va --enable-libdav1d \
    --enable-libopus --enable-libwebp --enable-ffnvcodec --enable-nvenc --enable-mediafoundation \
    --enable-encoder=hevc_amf,h264_amf,av1_amf,hevc_nvenc,h264_nvenc,av1_nvenc,hevc_mf,h264_mf,av1_mf,aac,mjpeg,mpeg4,libopus,libwebp,gif \
    --enable-decoder=h264,hevc,libdav1d,aac,mpeg4,png,mjpeg \
    --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,av1_d3d11va,av1_d3d11va2 \
    --enable-demuxer=mov,image2,png_pipe,jpeg_pipe \
    --enable-muxer=mp4,matroska,webm,gif,image2,webp \
    --enable-parser=h264,hevc,av1,aac,mpeg4video,png,mjpeg \
    --enable-bsfs \
    --enable-protocol=file \
    --enable-filter=buffer,buffersink,abuffer,abuffersink,format,aformat,null,anull,scale,crop,trim,atrim,setpts,asetpts,volume,amix,aresample,concat,split,avgblur,overlay,setsar,fps,palettegen,paletteuse,exposure,colorlevels,huesaturation,vibrance,colortemperature,cas,vignette,noise,fade,ebur128,atempo
make -j"$JOBS"
make install
CONFIGURE_LINE=$(sed -n 's/^FFMPEG_CONFIGURATION=//p' ffbuild/config.mak)

echo "== Import libraries for MSVC (avcodec.lib…)"
# make install also leaves its own import libraries in bin/: only DLLs belong there.
rm -f "$PREFIX"/bin/*.lib
for def in "$PREFIX"/lib/*.def; do
    base=$(basename "$def" .def)          # avcodec-63
    lib=${base%-*}                        # avcodec
    $HOST-dlltool -m i386:x86-64 -d "$def" -l "$PREFIX/lib/$lib.lib" -D "$base.dll"
done
$HOST-strip --strip-unneeded "$PREFIX"/bin/*.dll

echo "== Only Windows system DLLs"
allowed='^(kernel32|user32|advapi32|bcrypt|ole32|shell32|msvcrt|ucrtbase|api-ms-win-crt-[a-z0-9-]+|avcodec-[0-9]+|avformat-[0-9]+|avutil-[0-9]+|avfilter-[0-9]+|swscale-[0-9]+|swresample-[0-9]+)\.dll$'
for dll in "$PREFIX"/bin/*.dll; do
    for dep in $($HOST-objdump -p "$dll" | sed -n 's/^\s*DLL Name: //p'); do
        if ! [[ ${dep,,} =~ $allowed ]]; then
            echo "$(basename "$dll") depends on $dep, which Windows does not provide" >&2
            exit 1
        fi
    done
done

echo "== Archive $NAME.zip"
STAGE="$WORK/$NAME"
mkdir -p "$STAGE/licenses"
cp -r "$PREFIX/bin" "$PREFIX/include" "$STAGE/"
mkdir -p "$STAGE/lib"
cp "$PREFIX"/lib/*.lib "$PREFIX"/lib/*.def "$PREFIX"/lib/*.dll.a "$STAGE/lib/"
cp COPYING.LGPLv2.1 "$STAGE/LICENSE.txt"
cp "$WORK/dav1d-$DAV1D_VERSION/COPYING" "$STAGE/licenses/dav1d-COPYING.txt"
cp "$WORK/zlib-$ZLIB_VERSION/LICENSE" "$STAGE/licenses/zlib-LICENSE.txt"
cp "$WORK/opus-$OPUS_VERSION/COPYING" "$STAGE/licenses/opus-COPYING.txt"
cp "$WORK/libwebp-$WEBP_VERSION/COPYING" "$STAGE/licenses/libwebp-COPYING.txt"
cp "$WORK/libwebp-$WEBP_VERSION/PATENTS" "$STAGE/licenses/libwebp-PATENTS.txt"
# The headers archive has no licence file: the notice (MIT) heads every header.
sed -n '/^\/\//!q; s|^// \{0,1\}||p' "$WORK/amf-headers-$AMF_VERSION/AMF/core/Factory.h" \
    > "$STAGE/licenses/AMF-LICENSE.txt"
grep -q "MIT license" "$STAGE/licenses/AMF-LICENSE.txt"
sed -n '/\*\//q; s|^ \* \{0,1\}||p' \
    "$WORK/nv-codec-headers-$NVCODEC_VERSION/include/ffnvcodec/nvEncodeAPI.h" \
    > "$STAGE/licenses/nv-codec-headers-LICENSE.txt"
grep -q "Permission is hereby granted" "$STAGE/licenses/nv-codec-headers-LICENSE.txt"
cat > "$STAGE/BUILDINFO.txt" <<EOF
Raidtech Clipper slim FFmpeg build ($NAME)
FFmpeg $FFMPEG_VERSION, commit $FFMPEG_COMMIT, LGPL v2.1 or later
dav1d $DAV1D_VERSION (BSD-2-Clause), static in avcodec
zlib $ZLIB_VERSION (zlib licence), static in avcodec
Opus $OPUS_VERSION (BSD-3-Clause), static in avcodec
libwebp $WEBP_VERSION with libsharpyuv (BSD-3-Clause), static in avcodec
AMF headers $AMF_VERSION (MIT), interfaces only
NVIDIA codec headers $NVCODEC_VERSION (MIT), interfaces only
Recipe: scripts/ffmpeg/ of Raidtech Clipper (Dockerfile, build.sh, sources.txt)
configure $CONFIGURE_LINE

Sources (SHA-256):
$(cd /src && sha256sum -- *)
EOF
find "$STAGE" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
rm -f "/out/$NAME.zip"
(cd "$WORK" && find "$NAME" | LC_ALL=C sort | zip -X -q -@ "/out/$NAME.zip")

echo "== Sources bundle for the release"
SOURCES="$NAME-sources"
mkdir -p "$WORK/$SOURCES/recipe"
cp /src/* "$WORK/$SOURCES/"
cp /recipe/* "$WORK/$SOURCES/recipe/"
find "$WORK/$SOURCES" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
rm -f "/out/$SOURCES.tar"
(cd "$WORK" && tar --sort=name --owner=0 --group=0 --numeric-owner -cf "/out/$SOURCES.tar" "$SOURCES")

echo "== Done"
ls -l /out
