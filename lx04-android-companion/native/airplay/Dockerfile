# AirPlay engine for the LX04 (armeabi-v7a, Android 8.1).
#
# Shairport Sync and NQPTP are built as fully static musl executables, so they
# run on Android without Bionic's gaps (no pthread_cancel) and without any
# shared library. The companion app ships them as lib*.so and runs them as
# child processes; see AirPlayEngine.java.
#
#   ./build.sh            (wraps: docker build --platform linux/arm/v7 ...)
#
# Alpine 3.12 on purpose: its musl (1.1.24) predates the 64-bit-time syscalls
# (clock_gettime64, futex_time64…). Android 8.1 kills an app process outright
# (seccomp, SIGSYS) on any syscall outside its list, instead of returning
# ENOSYS, so a newer musl dies on its first clock read.
# Sources are fetched with a current Alpine (3.12's CA bundle no longer trusts
# every server) and copied into the build stage.
FROM --platform=$BUILDPLATFORM alpine:3.22 AS fetch
ARG SHAIRPORT_COMMIT=7ce90d89529dd760488f20592a7cbff626672f6c
ARG NQPTP_COMMIT=ab8fb67483411640fd7f1e193889482f2421c37c
RUN apk add --no-cache curl git \
 && mkdir /fetch && cd /fetch \
 && curl -fsSLo popt.tar.gz https://ftp.osuosl.org/pub/rpm/popt/releases/popt-1.x/popt-1.19.tar.gz \
 && echo "c25a4838fc8e4c1c8aacb8bd620edb3084a3d63bf8987fdad3ca2758c63240f9  popt.tar.gz" | sha256sum -c - \
 && git clone -q https://github.com/mikebrady/nqptp && git -C nqptp checkout -q ${NQPTP_COMMIT} \
 && git clone -q https://github.com/mikebrady/shairport-sync sps && git -C sps checkout -q ${SHAIRPORT_COMMIT}

FROM alpine:3.12 AS build

RUN apk add --no-cache build-base autoconf automake libtool pkgconf git curl xxd \
      linux-headers gettext-dev \
      libconfig-dev libconfig-static \
      openssl-dev openssl-libs-static \
      libsodium-dev libsodium-static \
      libplist-dev libplist-static libplist-util \
      libgcrypt-dev libgcrypt-static libgpg-error-dev libgpg-error-static \
      util-linux-dev

ARG FFMPEG_VERSION=7.1.2
ENV CFLAGS="-Os -march=armv7-a -mfpu=neon -mfloat-abi=hard -ffunction-sections -fdata-sections" \
    LDFLAGS="-static -Wl,--gc-sections" \
    PKG_CONFIG="pkg-config --static" \
    PKG_CONFIG_PATH=/usr/local/lib/pkgconfig

# FFmpeg, only what Shairport Sync uses: ALAC (classic and AirPlay 2 realtime),
# AAC (AirPlay 2 buffered), PCM (plain senders), and the resampler.
WORKDIR /src
RUN curl -fsSL https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz | tar xJ \
 && cd ffmpeg-${FFMPEG_VERSION} \
 && ./configure --prefix=/usr/local --enable-static --disable-shared \
      --disable-programs --disable-doc --disable-debug --disable-network \
      --disable-everything --disable-avdevice --disable-avfilter --disable-swscale \
      --disable-iconv --disable-zlib --disable-bzlib --disable-lzma --disable-xlib \
      --enable-decoder=alac,aac,pcm_s16be,pcm_s16le \
      --enable-parser=aac --enable-swresample --enable-small \
 && make -j"$(nproc)" && make install

# popt: Alpine 3.12 ships no static library.
COPY --from=fetch /fetch /src
RUN tar xzf popt.tar.gz \
 && cd popt-1.19 && ./configure --prefix=/usr/local --enable-static --disable-shared --disable-nls \
 && make -j"$(nproc)" && make install

COPY android_compat.c /src/android_compat.c
RUN gcc $CFLAGS -c /src/android_compat.c -o /src/android_compat.o

RUN cd /src/nqptp \
 && autoreconf -fi && ./configure LIBS="/src/android_compat.o" \
 && make -j"$(nproc)" && strip nqptp

COPY patches /src/patches
RUN cd /src/sps \
 && for p in /src/patches/shairport-sync/*.patch; do git apply "$p" || exit 1; done \
 && autoreconf -fi \
 && ./configure --with-ssl=openssl --with-airplay-2 --with-stdout --with-metadata \
      --with-stdin-remote --without-configfiles --with-os=linux \
      LIBS="/src/android_compat.o" \
 && make -j"$(nproc)" && strip shairport-sync

RUN mkdir /out && cp /src/sps/shairport-sync /out/libshairport.so \
 && cp /src/nqptp/nqptp /out/libnqptp.so \
 && file /out/* || true

FROM scratch
COPY --from=build /out/ /
