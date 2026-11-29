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
| The XMA decoder at `THREAD_PRIORITY_TIME_CRITICAL` (`e223ca0`) | the sound broke up again once the submitting thread ran at the decoder's own priority (highest) |
| The submitting thread at `THREAD_PRIORITY_HIGHEST` (`0ac7813`; `VICTORY_SUBMIT_CORE=0` turns it off) | four interleaved pairs, all one way: 57.2 / 54.9 / 57.7 / 59.0 ms against 62.0 / 59.4 / 58.8 / 62.7, ~3.5 ms (~6 %) a frame |

## An even 30 on the screen (`VICTORY_NATIVE_FPS_CAP=15`, in the FSR launcher)

With frame generation 2x the window title's counts, every half second of
two walks (launcher settings, build `0ac7813`): native median 16 fps (12-23),
shown median 32 (23-46), within 28-32 only 45 % of the time. `pace.rs`
(`db04035`) holds each present until its turn on a high-resolution timer
(a late frame goes at once and the rhythm restarts from it). At 15: native
15 (14-15), shown median 30, 10th percentile 29, lowest 27, within 29-31 96 %
and within 28-32 99 % of the time; frame-time medians 66.7 / 66.7 ms, p95
66.8 / 67.0. Presents waited 11-12 ms a frame on average: real frames had
room to spare. The title's clock (`--fps 30`) is not touched.

## Stutter, faces and cutscene garbage (2026-11-29, the user's own session)

- Most of the stutter in that session was ours: builds and a `preload` run
  beside the game took it to 8-9 fps for minutes (60-266 frames over 100 ms a
  minute). With nothing beside it: 0-16 such frames a minute, 150-490 ms each,
  and every one looked at fell on new pipelines being made at their first
  bind (shaders translated and host pipelines created mid-frame; 5,191 first
  binds in 28 minutes). A `preload` after every change of the translator is
  what keeps them away. Nothing heavy is run while the user plays.
- Faces and hands: upstream's three fixes taken (`d0cf380` a prelude upload
  rechecked at submission, the "confetti faces" of a baked skin texture
  overwritten under THIN; `711a220` the heads' blend-shape map made at
  pipeline creation; `59ec976` the face programs exempt from the LDS bounds,
  "only eyes and teeth"). The last changes the shader cache's key: one
  `preload`, about an hour on this PC, re-made everything.
- Cutscene garbage (a milky blend of two shots, black teeth, the letterbox
  bars filled): FSR 3 generated a frame across a camera cut. `ef9a551` leaves
  out the generated frame in front of a frame the title starts its upscaler
  over at (`VICTORY_FSR_CUT_OFF=0`: as before), and logs the cuts.
- F1: EVEN FRAMES (15 / 20 / 30 / off), changed live (`f5f6d97`).
- Waits for new memory (`resident_at`, counted by site from `021b5b3`):
  upload buffers 6-11 a frame and 2-7 ms, up to 651 ms on the submitting
  thread for a 64 MiB staging block; host copies of title buffers 5-8 a
  frame, 3-6 ms. Upload buffers are now made resident with no wait
  (`VICTORY_UPLOAD_WAIT_RESIDENT=1`: as before), and texture blocks are made
  outside the pool's lock (upstream `7392f58`). Two pairs, launcher settings:
  frames over 100 ms 6 + 18 against 22 + 14, worst 143 / 447 ms against
  301 / 302; no device loss. The longest waits left are the host copies'
  on `victory-ahead`, the thread that makes 64 KiB buffers ahead, which no
  frame waits for. `VICTORY_EARLY_ALL=1` (every pipeline made when the title
  creates it): one run, 123 frames over 100 ms, median 72.8 ms; off.
- Left: bursts of 150-450 ms when a new area streams in (dozens of title
  buffers getting card copies a frame, the texture room full for a moment,
  decoration bakes, new pipelines).
- What holds those frames (diagnostics build, `VICTORY_TIMELINE` at the
  walk's end, 37 frames of 90 ms or more of 160): on each one's chain about
  35 ms of streaming (DirectStorage reading the source, zlib, BCPack), 26 ms
  of the title's own code on its main thread, 16 ms of the title's
  `XMemMapPhysicalPages`, 11 ms of threads woken and not running yet, and
  list calls of 300-400 ms on the list threads (most of it outside our
  spans; `execute_indirect` 36-41 ms a frame in calls of 50 us or more). A
  sampling profile of the list threads there: 79 % idle, `State::bind`
  14 %, nothing else above 9 %.
- The title's archives read through the host's file cache (sunmisc's
  `def7cda`, `082c5c3`, branch `try-files`): in the scene 12 s sooner (66 s
  against 78 s, both runs), but frames over 100 ms 36 + 11 against 18 + 17,
  worst 484 / 193 against 304 / 304 ms (85 % of the PC's memory in use: the
  cache competes with the title). Not taken.

## The submitting thread's priority and core (2026-11-29)

A profile of a walk had the submitting thread on a processor about 65 % of
the time (29.3 s of processor time in 45 s) although it was in a submission
92 % of it: the title's threads, eight translating lists and our helpers
(all at its priority, above normal) kept every one of the 16 busy. Branch
`try-core` (merged) gives it either a fast core of its own, both hardware
threads (`VICTORY_SUBMIT_CORE=1`: the process's default CPU sets and the
helpers' fast cores leave it out; the title's `SetThreadGroupAffinity` masks
too, now through victory-hle, though the title made none) or only
`THREAD_PRIORITY_HIGHEST` (the default now, `VICTORY_SUBMIT_PRIORITY`).
One build, interleaved walks:

| Submitting thread | Medians (ms) | p95 |
|---|---|---|
| above normal, as before | 56.9, 60.2, 62.0, 59.4 | 65.4, 69.3, 71.2, 68.8 |
| a core of its own, highest | 57.4, 54.5, 56.9, 56.7 | 70.3, 64.9, 67.8, 67.5 |
| highest only | 57.2, 54.9 | 66.0, 64.8 |

With a core of its own the helpers lose two logical processors: its
refreshes took 21 ms a frame instead of 17, and one run had 5 frames over
100 ms. Highest only, against the installed build (`18005de`'s code): 57.7 /
59.0 against 58.8 / 62.7.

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
  LATE_WAIT_LISTS=512, LEVELS_ON_DEMAND=1, RIPE_BLOCKS=4, MEMORY_MAP=0), all
  ten on top of ours, background walk, two pairs (2026-11-28): medians 60.9 /
  60.8 ms against 64.9 / 57.3, p95 74.1 / 70.7 against 77.0 / 66.3, frames
  over 100 ms 6 + 5 against 5 + 1. Noise; not kept, not bisected.
- runkis-nvidia (runkmaskin, the same VIctory-NVIDIA lineage) ported its old
  base's CPU work; cherry-picked cleanly here on branch `try-runk` with
  MatyEjsr's `VICTORY_HEAP_ROUND` and `VICTORY_JOIN_BARRIERS` (Belobug's; one
  conflict, `HostList`'s allocator): AVX2 `changed_runs`, the list threads'
  FxHash/`WordKey` maps and batched retirement, the submitting thread's
  register of card copies, and the switches `VICTORY_TABLE_CACHE`,
  `VICTORY_HEAP_ROUNDS_EARLY`, `VICTORY_COPY_VECTOR`, `VICTORY_FETCH_PARTS`
  (16 unit tests pass). MatyEjsr's `ebe83fca` (make_listed twins, slot sets,
  atomic wide barrier) conflicts in all four files with those and was left.
  Background walks, 2026-11-29:

  | Build / switches | Medians (ms) | p95 | Worst | Over 100 ms |
  |---|---|---|---|---|
  | main (`18005de`) | 55.1, 57.6 | 65.0, 65.8 | 104.6, 94.2 | 2, 0 |
  | `try-runk`, no switch | 56.4, 59.4, 59.7 | 66.1, 68.5, 69.0 | 86.2, 106.7, 500.8 | 0, 2, 2 |
  | `try-runk` + TABLE_CACHE, HEAP_ROUNDS_EARLY, COPY_VECTOR, FETCH_PARTS=4, JOIN_BARRIERS, HEAP_ROUND=64 | 57.1, 55.6 | 65.7, 64.6 | 96.7, 115.6 | 0, 3 |

  No gain over main; not merged. The log says why most switches have nothing
  to do here: the heaps' rounds are already asked at the title's submit
  (`HEAP_SYNC_AT_SUBMIT`; the submitting thread waited 0.01 ms a frame for
  them), the relay fetched nothing in parts (0 fetches), and joined barriers
  were 4-12 calls a frame (331 asked, 172 made at most).
- A refresh's runs of 1 MiB and more go to the kept threads in 256 KiB
  parts (`Shadow::take_all`); branch `try-take` makes the threshold a switch
  (`VICTORY_TAKE_WIDE_KB`). 4096 against the default 1024, one build, two
  pairs: medians 53.7 / 57.2 ms against 56.2 / 57.8, p95 64.6 / 65.2 against
  65.1 / 66.2. Within noise; not merged.

## Renderer port 1 (`VICTORY_PORT_CONSTANTS=1`)

The title's 185 MB 32-bit graphics heap opened in place: no host copy, no
send, no compare (8,161 constant fills a frame read out of it on the CPU).
The CPU's side shrinks as promised: preparing ~37 ms a frame instead of
~48, copies 25 MB in ~15 ms instead of 42 MB in ~23, copies in the card's
memory 7.4 ms instead of 11.6. But the card, which now reads and writes that
heap in the PC's memory over the bus, goes from ~62 % busy to ~95 %, and the
frame is the card's. Two pairs: medians 62.5 / 60.7 ms against 57.5 / 58.9,
p95 69.4 / 66.3 against 65.8 / 67.6, over 100 ms 7 + 7 against 8 + 4. Worse;
off. (Resizable BAR is on here, BAR1 16 GiB, PCIe 4.0 x16.)

## Card memory the CPU maps (resizable BAR)

`VICTORY_WC_BAR=1` puts the copies of write-combined title buffers in card
memory the CPU maps (`D3D12_HEAP_TYPE_GPU_UPLOAD`): no CPU's side, nothing
sent up, no hashes or compare. `VICTORY_WINDOWS_BAR_MB` does the same for
windows outside buffers. Background walks, ports\ build (`18005de`):

| Switches | Medians (ms) | p95 | Picture |
|---|---|---|---|
| none | 57.3, 58.4 | 65.8, 66.9 | right |
| WC_BAR=1 + WINDOWS_BAR_MB=1024 | 48.6, 49.6 | 59.1, 58.9 | broken |
| WINDOWS_BAR_MB=1024 | 56.9 | 65.7 | right |
| WC_BAR=1 | 50.2 | 60.2 | broken |

The gain is `WC_BAR`'s (preparing ~35 ms a frame instead of ~48), and so is
the damage: light that flickers, blown out or black, in blocks, skin and
cloth dark. A refresh of such a copy wrote whole pages of title memory over
the mapping, and with it over what shaders had written there and the title
never touched (with `VICTORY_WC_NO_BACK`, on in `victory play`, that never
comes back to title memory).

And the gain was the damage's: the title drew less (2,850-3,170 draws a
frame against 4,200-5,270, from 42 MB of copies a frame down to 25-33), as
if what its GPU culling wrote there was lost. Branch `try-wcbar` keeps the
title's bytes of such a copy in the PC's memory (a mirror) and writes into
the mapping only the dwords the title changed since (`VICTORY_WC_BAR_EXACT`,
on with `WC_BAR`): ~3 MB compared and ~0.1 MB in ~7,000 runs written a
frame. The picture is right then, and so is the speed: two pairs, medians
57.2 / 53.3 ms against 55.1 / 55.3 (same build without `WC_BAR`). No gain;
not merged.

## Upstream VIctory-NVIDIA of 2026-11-28 (`923e38c`)

264 commits past this base, many of them on the submitting thread (a
lock-free `nothing_new`, AVX2 page compares in refreshes, `send::take` on
several threads, the submitting thread on a core of its own, cheaper heap
passes). Branch `try-upstream`: it with this base's own commits on top (the
fault unlock is upstream's already; the bitfield patch, off and slower, left
out). Its shader translator differs, so it got a cache of its own
(`VICTORY_CACHE_DIR`) and a `preload` (19 min of pipelines, 8,192 of 8,210)
before it was measured; its first unwarmed run crashed once in the opening
streaming (the title's own crash report, "Unsignaled CrossQueueBarrier"),
the next did not. Warmed, two pairs against this base:

| Build | Medians (ms) | p95 | Worst | Over 100 ms |
|---|---|---|---|---|
| `try-upstream` | 62.4, 62.1 | 73.6, 75.3 | 115.2, 121.9 | 22, 30 |
| this base | 55.8, 56.0 | 64.6, 64.2 | 87.3, 96.6 | 0, 0 |

Worse here by ~6 ms and with stutters; not taken. (Its submitting thread:
53 ms of preparing a frame, 10,094 refreshes in 40 flushes; this base's about
48 and 8,300.)

`VICTORY_TITLE_PRIORITIES=0` (the title's idle and lowest threads keep their
priorities instead of below normal; Whiplash's preset sets it): two pairs,
58.6 / 60.3 ms against 55.2 / 57.5, p95 68.5 / 71.1 against 64.9 / 66.8.
Worse; off.

Whiplash: no public repository of that name; the one related snapshot,
Ancient-Souzou/Whiplash-Contribution (an AMD fork of the AvatarManz line),
runs `PORT_CONSTANTS`/`PORT_CBV`/`PORT_GUARD` (measured above, or absent
here) and the switches `victory play` sets already.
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

The submitting thread's own spans (8 frames of a walk, ~68 ms a frame;
`tools/bench/sub.py`): refreshes of copies ~21 ms a frame, ~10 ms of it
waiting for the kept threads (`WaitOnAddress` under "work spread over
threads": ~45 waits a frame of ~0.13 ms in single copies' refreshes, the
rest in the batched ones); the lists' steps ~16 ms (10 ms its own); copies
in the card's memory ~10 ms; the submission lock ~4 ms; `GetWriteWatch`
~2.5 ms; `ExecuteCommandLists` ~2 ms.

A sampling profile of the same walk (diagnostics build, `VICTORY_PROFILE`
every 3 ms for 45 s, 8,681 samples of `victory-submit`; symbols with
`tools/bench/prof.py`), share of the thread's samples:

| Where | Share |
|---|---|
| work spread over the kept threads (`wide`, `wide_each`) | 29.7 % (9.3 % waiting for them in `ntdll`) |
| the NVIDIA driver under `Host::submit` (`ExecuteCommandLists`), with `win32u` and `D3D12Core` | ~12 % |
| `watch::writes` (`GetWriteWatch`, asked once and ahead) | 9.9 % |
| `Host::take_steps` | 8.3 % |
| `Shadow::nothing_new` | 5.3 % |
| texture refreshes (`Staging::refresh`) | 4.7 % |
| the diagnostics build's counting allocator (not in release) | ~4 % |

## Launchers

`scripts/rtx3080ti/*.cmd`, to be put beside `victory.exe` and the title.
