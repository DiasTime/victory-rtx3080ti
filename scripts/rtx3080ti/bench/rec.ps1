# Recording of a run: screenshots twice a second with the window title (fps),
# contact sheets of 16, and a frame-time chart from the log's frame lines.
# Dot-source after g.ps1:  Record-Run "label" @(opts) [exe] [seconds]
Add-Type -AssemblyName System.Drawing

function Record-Run([string]$label, [string[]]$opts, [string]$exe = "C:\GTA VI v1.0.2.1\victory.exe", [int]$sec = 60, [double]$every = 0.5) {
  $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
  $dir = "C:\GTA VI v1.0.2.1\records\$stamp-$label"
  New-Item -ItemType Directory -Force $dir | Out-Null
  Start-Play $opts $exe; Start-Sleep 20
  $e = Enter-Scene 300
  $t0 = Get-Date; $from = $t0.ToUniversalTime(); $n = 0; $rows = @()
  while (((Get-Date) - $t0).TotalSeconds -lt $sec) {
    $p = Get-GameWin
    if ($p) {
      [GK]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
      $r = New-Object GK+R; [GK]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
      $w = $r.Ri - $r.L; $h = $r.B - $r.T
      $bmp = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($bmp)
      $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
      $small = New-Object Drawing.Bitmap $bmp, 640, ([int](640 * $h / $w))
      $t = ((Get-Date) - $t0).TotalSeconds
      $title = $p.MainWindowTitle
      $fps = if ($title -match '([\d.]+) ms/frame') { $Matches[1] } else { '' }
      $f = "{0}\{1:D4}.png" -f $dir, $n; $small.Save($f)
      $rows += [pscustomobject]@{ n = $n; t = [math]::Round($t, 1); ms = $fps; title = $title }
      $g.Dispose(); $bmp.Dispose(); $small.Dispose(); $n++
    }
    Start-Sleep -Milliseconds ([int]($every * 1000))
  }
  $rows | Export-Csv "$dir\frames.csv" -NoTypeInformation -Encoding UTF8
  # Frame-time lines of the log during the recording.
  $L = Get-ChildItem "$env:LOCALAPPDATA\victory\logs" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  Copy-Item $L.FullName "$dir\run.log"
  $ft = @()
  foreach ($line in (Get-Content $L.FullName | Select-String 'frame times:')) {
    $x = $line.Line -replace '\x1b\[[0-9;]*m', ''
    if ($x -match '^(\S+)Z' -and ($d = [datetime]::Parse($Matches[1])) -ge $from -and $x -match 'median ([\d.]+) ms, p95 ([\d.]+), p99 ([\d.]+), longest ([\d.]+)') {
      $ft += [pscustomobject]@{ t = [math]::Round(($d - $from).TotalSeconds, 1); median = [double]$Matches[1]; p95 = [double]$Matches[2]; p99 = [double]$Matches[3]; longest = [double]$Matches[4] }
    }
  }
  $ft | Export-Csv "$dir\frametimes.csv" -NoTypeInformation -Encoding UTF8
  Make-Sheets $dir $rows
  Make-Chart $dir $ft
  "$label | $e | $n shots | $dir"
}

# Gameplay bench: enter the scene, wait $pre seconds (the opening cutscene
# runs into the first playable part), then walk and turn for $sec seconds
# (W held, J/L turns of the camera, now and then A/D), recording as above.
function Hold-Key([int]$vk, [int]$ms) {
  $p = Get-GameWin; if (-not $p) { return }
  [GK]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
  $sc = [byte][GK]::MapVirtualKey($vk, 0)
  [GK]::keybd_event([byte]$vk, $sc, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $ms; [GK]::keybd_event([byte]$vk, $sc, 2, [UIntPtr]::Zero)
}
function Record-Walk([string]$label, [string[]]$opts, [string]$exe = "C:\GTA VI v1.0.2.1\victory.exe", [int]$pre = 80, [int]$sec = 60) {
  $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
  $dir = "C:\GTA VI v1.0.2.1\records\$stamp-$label"
  New-Item -ItemType Directory -Force $dir | Out-Null
  Start-Play $opts $exe; Start-Sleep 20
  $e = Enter-Scene 300
  Start-Sleep $pre
  $t0 = Get-Date; $from = $t0.ToUniversalTime(); $n = 0; $rows = @()
  # A walking pattern: forward with camera turns, a strafe, forward again.
  $moves = @(@(0x57, 2500), @(0x4C, 600), @(0x57, 2500), @(0x4A, 900), @(0x44, 800), @(0x57, 3000), @(0x4A, 600), @(0x41, 800))
  $m = 0
  while (((Get-Date) - $t0).TotalSeconds -lt $sec) {
    $mv = $moves[$m % $moves.Count]; $m++
    $job = Start-Job -ScriptBlock { param($vk, $ms, $tools) . "$tools\g.ps1"; . "$tools\rec.ps1"; Hold-Key $vk $ms } -ArgumentList $mv[0], $mv[1], $TOOLS
    $until = (Get-Date).AddMilliseconds($mv[1])
    while ((Get-Date) -lt $until) {
      $p = Get-GameWin
      if ($p) {
        $r = New-Object GK+R; [GK]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
        $w = $r.Ri - $r.L; $h = $r.B - $r.T
        $bmp = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
        $small = New-Object Drawing.Bitmap $bmp, 640, ([int](640 * $h / $w))
        $title = $p.MainWindowTitle; $fps = if ($title -match '([\d.]+) ms/frame') { $Matches[1] } else { '' }
        $small.Save(("{0}\{1:D4}.png" -f $dir, $n))
        $rows += [pscustomobject]@{ n = $n; t = [math]::Round(((Get-Date) - $t0).TotalSeconds, 1); ms = $fps; title = $title }
        $g.Dispose(); $bmp.Dispose(); $small.Dispose(); $n++
      }
      Start-Sleep -Milliseconds 450
    }
    Wait-Job $job -Timeout 5 | Out-Null; Remove-Job $job -Force
  }
  $rows | Export-Csv "$dir\frames.csv" -NoTypeInformation -Encoding UTF8
  $L = Get-ChildItem "$env:LOCALAPPDATA\victory\logs" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  Copy-Item $L.FullName "$dir\run.log"
  $ft = @()
  foreach ($line in (Get-Content $L.FullName | Select-String 'frame times:')) {
    $x = $line.Line -replace '\x1b\[[0-9;]*m', ''
    if ($x -match '^(\S+)Z' -and ($d = [datetime]::Parse($Matches[1])) -ge $from -and $x -match 'median ([\d.]+) ms, p95 ([\d.]+), p99 ([\d.]+), longest ([\d.]+)') {
      $ft += [pscustomobject]@{ t = [math]::Round(($d - $from).TotalSeconds, 1); median = [double]$Matches[1]; p95 = [double]$Matches[2]; p99 = [double]$Matches[3]; longest = [double]$Matches[4] }
    }
  }
  $ft | Export-Csv "$dir\frametimes.csv" -NoTypeInformation -Encoding UTF8
  Make-Sheets $dir $rows; Make-Chart $dir $ft
  $med = @($ft | ForEach-Object median | Sort-Object); $p95 = @($ft | ForEach-Object p95 | Sort-Object); $lg = @($ft | ForEach-Object longest | Sort-Object)
  "{0} | {1} | {2} shots | median {3} ms, p95 {4}, worst {5} | {6}" -f $label, $e, $n, $med[[int]($med.Count/2)], $p95[[int]($p95.Count/2)], $lg[-1], $dir
}

function Make-Sheets([string]$dir, $rows) {
  $font = New-Object Drawing.Font 'Consolas', 14, ([Drawing.FontStyle]::Bold)
  $tw = 320; $th = 180; $cols = 4
  for ($s = 0; $s * 16 -lt $rows.Count; $s++) {
    $sheet = New-Object Drawing.Bitmap ($tw * $cols), ($th * 4)
    $g = [Drawing.Graphics]::FromImage($sheet); $g.Clear([Drawing.Color]::Black)
    for ($i = 0; $i -lt 16; $i++) {
      $k = $s * 16 + $i; if ($k -ge $rows.Count) { break }
      $img = [Drawing.Image]::FromFile(("{0}\{1:D4}.png" -f $dir, $rows[$k].n))
      $x = ($i % $cols) * $tw; $y = [math]::Floor($i / $cols) * $th
      $g.DrawImage($img, $x, $y, $tw, $th); $img.Dispose()
      $text = "t={0}s {1}ms" -f $rows[$k].t, $rows[$k].ms
      $g.FillRectangle([Drawing.Brushes]::Black, $x, $y, 190, 22)
      $g.DrawString($text, $font, [Drawing.Brushes]::Yellow, $x + 2, $y + 1)
    }
    $sheet.Save(("{0}\sheet-{1:D2}.png" -f $dir, $s)); $g.Dispose(); $sheet.Dispose()
  }
}

function Make-Chart([string]$dir, $ft) {
  if (-not $ft -or $ft.Count -lt 2) { return }
  $ft = @($ft | Sort-Object t)
  $W = 1200; $H = 400; $pad = 40
  $bmp = New-Object Drawing.Bitmap $W, $H; $g = [Drawing.Graphics]::FromImage($bmp)
  $g.Clear([Drawing.Color]::FromArgb(20, 20, 24)); $g.SmoothingMode = 'AntiAlias'
  $font = New-Object Drawing.Font 'Consolas', 10
  $maxT = ($ft | Measure-Object t -Maximum).Maximum; $maxMs = 250
  $toX = { param($t) $pad + ($W - 2 * $pad) * $t / $maxT }
  $toY = { param($ms) $H - $pad - ($H - 2 * $pad) * [math]::Min($ms, $maxMs) / $maxMs }
  foreach ($ms in 33.3, 66.7, 100) { $ly = & $toY $ms; $g.DrawLine((New-Object Drawing.Pen ([Drawing.Color]::FromArgb(70, 70, 80))), $pad, $ly, $W - $pad, $ly); $g.DrawString("$ms ms", $font, [Drawing.Brushes]::Gray, 2, $ly - 7) }
  $series = @(@('longest', [Drawing.Color]::IndianRed), @('p95', [Drawing.Color]::Orange), @('median', [Drawing.Color]::LightGreen))
  foreach ($s in $series) {
    $pen = New-Object Drawing.Pen $s[1], 2
    for ($i = 1; $i -lt $ft.Count; $i++) { $g.DrawLine($pen, (& $toX $ft[$i - 1].t), (& $toY $ft[$i - 1].($s[0])), (& $toX $ft[$i].t), (& $toY $ft[$i].($s[0]))) }
  }
  $g.DrawString("green: median   orange: p95   red: longest frame (per 1-5 s window)", $font, [Drawing.Brushes]::White, $pad, 8)
  $bmp.Save("$dir\frametimes.png"); $g.Dispose(); $bmp.Dispose()
}


