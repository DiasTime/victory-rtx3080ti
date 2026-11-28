# Gameplay bench (background)

PowerShell helpers that start the game, walk through the first playable
part, and record frame times and screenshots. With `bg.ps1` it all happens
behind other windows: keys go through `VICTORY_KEYS_FILE`, screenshots through
`PrintWindow(PW_RENDERFULLCONTENT)`, and the test copy's sound is muted for the
run (and unmuted after). The user can keep using the PC (watching videos),
which makes numbers a bit noisier.

```powershell
. 'C:\GTA VI v1.0.2.1\tools\bench\g.ps1'
. 'C:\GTA VI v1.0.2.1\tools\bench\rec.ps1'
. 'C:\GTA VI v1.0.2.1\tools\bench\bg.ps1'
$o = @('--series-s','--fps','30','--set','VICTORY_CARD_AWAKE=0')
Record-WalkBg 'label' $o 'C:\GTA VI v1.0.2.1\ports\victory.exe'
# -> "label | in scene after N s | shots | median X ms, p95 Y, worst Z | over 50 ms: a, over 100 ms: b | <records dir>"
```

Rules learned the hard way:

- Never run `victory.exe` from the root folder in a bench (`Start-PlayBg` refuses):
  that is the user's copy, and Windows remembers a per-app mute. Use
  `base\` (a copy of the installed build), `ports\` or `try\`.
- Do not build, run tests or do anything CPU-heavy while a run is going: it
  shows up directly in the frame times.
- A/B needs at least two pairs, alternating (base, new, base, new). Run-to-run
  noise is about 2-5 ms on the median.
- Values after `--set` must not contain spaces (`play` splits them).
- `play` drops `VICTORY_*` variables it does not know; pass them with `--set`.

Records land in `C:\GTA VI v1.0.2.1\records\<stamp>-<label>\` (PNG shots,
contact sheets, `frametimes.png` chart, `run.log`).

`*.py` are one-off analysis scripts for timeline traces and logs (run with
`py -3 -I`). `C:\GTA VI v1.0.2.1\bcdump\` holds 4,352 real BCPack chunks with
their outputs for `cargo test --release -p victory-formats bcpack_real_bench
-- --ignored --nocapture` (set `VICTORY_BCPACK_CASES` to that folder).

`seq.ps1` runs a series of background walks, one line each in an output file:

```powershell
powershell -File seq.ps1 out.txt "a1|C:\...\ports\victory.exe|-" "b1|C:\...\try\victory.exe|VICTORY_X=1;VICTORY_Y=2" ...
```

(`label|exe|switches`, switches `;`-separated, `-` for none; alternate them.)

`prof.py` reads a `VICTORY_PROFILE=<from s>,<to s>,<ms>,<file>` profile of a
diagnostics build (`--features diagnostics`) and prints one thread's time by
function, with the PDB's symbols: `py -3 -I prof.py <file> <the diagnostics
victory.exe> victory-submit 40`.
