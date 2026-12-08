# AirPlay engine (Shairport Sync + NQPTP for the LX04)

`./build.sh` (Docker or OrbStack with arm/v7 emulation) rebuilds `../../airplay/jniLibs/armeabi-v7a/`:

| file | what | licence |
|---|---|---|
| `libshairport.so` | [Shairport Sync](https://github.com/mikebrady/shairport-sync) 5.6.3, AirPlay 1 + 2, static musl executable | Shairport Sync's own (MIT-style), see its `LICENSES` |
| `libnqptp.so` | [NQPTP](https://github.com/mikebrady/nqptp) 1.2.9, AirPlay 2's PTP clock, run as root | GPL-2.0; source: the pinned upstream commit, unmodified |

Both bundle a minimal static FFmpeg 7.1 (LGPL-2.1: ALAC, AAC, PCM decoders and the resampler);
this directory is everything needed to relink them.

Why it is built this way:

- **Static musl from Alpine 3.12** (musl 1.1.24, before 64-bit-time syscalls): Android 8.1 kills
  an app process outright on a syscall outside its seccomp list.
- **`android_compat.c`**, linked into both: shared memory through a file in the app's storage
  (`$NQPTP_SHM_DIR`), old ARM syscalls redone through their allowed equivalents (and the hot ones,
  poll / select / accept, replaced outright), inherited descriptors closed at start.
- **Patches** (`patches/shairport-sync/`, our own): `0001` AirPlay 2 remote control from commands
  on stdin; `0002` AirPlay 2 elapsed time on the metadata pipe (`aelp`, AirPlay 2 sends no
  `prgr`), for the progress bar.

The app side lives in its own package, `com.lx04.airplay` (`../../airplay/`, built with the
companion by `build_apk.sh`): told 「退下」, XiaoAi force-stops whatever third-party app is on screen,
so the receiver must not be the companion. The companion mirrors its state and sends the remote
commands over a Messenger (`AirPlayLink`); when the companion is stopped, the receiver starts it
again. `AirPlayService` (process, mDNS through Android's NSD from the `metadata` mDNS
backend, metadata, volume, audio focus), `AirPlayOutput` (48 kHz AudioTrack with smooth
clock-drift resampling instead of Shairport's frame stuffing), `RootShell` (starts NQPTP through
the ROM's root adbd), `NowPlayingView` (the 正在播放 page).
