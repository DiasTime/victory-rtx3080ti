# Tuning notes: i5-13400F + RTX 3080 Ti 12 GB + 32 GB RAM

Base: [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)
`63b902f`, built with `-C target-cpu=native`, fat LTO, one codegen unit.
Measured in the opening cutscene (Series S profile, DLSS Quality), from the
log's 5-second frame time lines.

## What helped

| Change | Result |
|---|---|
| `VICTORY_CARD_AWAKE=0` (the fork turns it on) | its keep-awake compute loop held the 3080 Ti at ~97 % busy even on a black loading screen; off: 1 % there, and the cutscene went from ~3 fps to ~13-17 |
| A page file of 40 GB (32 GB RAM) | commit had 1 GB left before; the layer's pressure mode throttled streaming from the first frames |
| XMA decoder at `THREAD_PRIORITY_HIGHEST` (`eb5e0e9`) | with every processor busy the decoder came late and sound broke up |
| FSR 3 frame generation 2x at the title's own 30 | about 13-17 native frames, 25-33 shown |

## BCPack decoder

The texture unpacker runs on the DirectStorage workers. On 4,352 chunks the
title streamed in a walk through the prison (`VICTORY_BCPACK_DUMP=<dir>` saves
them; `bcpack_real_bench` reads them back and checks every output byte):

| Format | Before | After |
|---|---|---|
| BC1 (88 % of the bytes) | 48 MB/s | 115 MB/s |
| BC5 | 32 MB/s | 95 MB/s |
| BC7 | 15 MB/s | 33 MB/s |

The lanes' steps run 8 at a time with AVX2 (headers and fragment ends one by
one, as before), BC7 index sets and endpoint channels are packed a word at a
time. In play (background walks, two pairs) the medians stayed within noise
(60.9 / 64.4 ms against 60.9 / 65.2); frames over 100 ms: 1 and 2 against 2
and 13.

## Other forks looked at (2026-11-28)

- MatyEjsr/VIctory-RTX3090 (29.9 fps steady on a 7800X3D, where this base
  measured 22.5): its big win, `VICTORY_GPU_ONLY_COPYBACK=2` (from
  maren-halv/VIctory-Fast), ported on branch `try-gpu-only` (not merged):
  0 buffers promoted here, medians 59.5 / 58.5 ms against 59.4 / 58.6. This
  base copies back through the landing (`VICTORY_LAND`, ~330 pieces and ~5 MB
  a frame), which the port does not hook.
- Its launcher's switch values (SUBMIT_FRAMES=2, SUBMIT_DEPTH=128,
  WIDE_SPIN=250, WIDE_THREADS=3, JOIN_PARTS=12, JOIN_LISTS=96,
  LATE_WAIT_LISTS=512, LEVELS_ON_DEMAND=1, RIPE_BLOCKS=4, MEMORY_MAP=0): not
  measured cleanly yet.
- trustno1-coder/VIctory-NVIDIA since our base: mouse and keyboard controls,
  MFG Unlocker loading (a third-party DLL for DLSS frame generation on RTX 30;
  not tried).

## Not to do

`--fps` below 30: it sets the title's clock too (`VICTORY_FRAME_INTERVAL_US`), and
at 15 the game itself ran at half speed, although frames were evener.

## Measured and not worth it here

Within noise (base 62-74 ms a frame between runs), or worse in play: `VICTORY_PASSES_HOT=0`
(walking: 63.6 ms median, p95 75.1, against 62.2 and 71.7), `VICTORY_HELPER_PRIORITY=0` (66.4, p95 82.1), `VICTORY_VIEW_THREADS=8`,
`VICTORY_FAST_CORES=3`, `VICTORY_THIN_THREADS=6`, `VICTORY_D3D12_BACKGROUND=0`,
`VICTORY_SOFT_VIEWS=1` (the GPU side made 15,447 of the lazy views real
anyway), and renderer port 2 from avatarmanz/VIctory-7900XTX
(`VICTORY_PORT_DESCRIPTORS=1`, branch `nvidia-ports`): 62.7 ms against 63.0.

## Where the frame goes (timeline, 3 frames)

The submitting thread is the wall (~60 ms a frame); the card is 40-60 % busy
and idle ~30 ms a frame behind it. On the title's threads, per 3 frames:
578 ms in guard faults (3,402 of them) and 357 ms in `XMemMapPhysicalPages`
(812 calls). The CPU (6 P + 4 E cores, 16 threads) is near 100 %.

## Launchers

`scripts/rtx3080ti/*.cmd`, to be put beside `victory.exe` and the title.
