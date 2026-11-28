# Helpers to drive and watch the game window. Dot-source: . g.ps1
Add-Type -AssemblyName System.Drawing
if (-not ('GK' -as [type])) {
Add-Type @"
using System; using System.Runtime.InteropServices;
public class GK {
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
 public static void Press(byte vk, int ms){ byte sc=(byte)MapVirtualKey(vk,0); keybd_event(vk,sc,0,UIntPtr.Zero); System.Threading.Thread.Sleep(ms); keybd_event(vk,sc,2,UIntPtr.Zero);} }
"@
}
$global:TOOLS = $PSScriptRoot
# Run-time files (keys file, launcher logs): a folder without spaces, since
# `victory.exe play` takes --set VICTORY_KEYS_FILE=<path> as one word.
$global:SP = Join-Path $env:LOCALAPPDATA 'victory/bench'
New-Item -ItemType Directory -Force $SP | Out-Null
function Get-GameWin { (Get-Process victory -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1) }
function Save-Shot([string]$name) {
  $p = Get-GameWin; if (-not $p) { return "no game window" }
  [GK]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; Start-Sleep -Milliseconds 700
  $r = New-Object GK+R; [GK]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.Ri-$r.L), ($r.B-$r.T)
  $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
  $small = New-Object Drawing.Bitmap $bmp, ([int](($r.Ri-$r.L)/2)), ([int](($r.B-$r.T)/2))
  $f = "$SP\$name.png"; $small.Save($f); $g.Dispose(); $bmp.Dispose(); $small.Dispose(); $f
}
function Send-GameKey([int]$vk, [int]$ms = 120) {
  $p = Get-GameWin; if (-not $p) { return "no game window" }
  [GK]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; Start-Sleep -Milliseconds 300
  [GK]::Press([byte]$vk, $ms)
}
function Get-GameStat {
  $p = Get-GameWin
  $smi = nvidia-smi --query-gpu=utilization.gpu,utilization.memory,power.draw,memory.used --format=csv,noheader
  $o = Get-CimInstance Win32_OperatingSystem
  "{0} | GPU {1} | commit free {2:N1} GB | RAM free {3:N1} GB | priv {4:N1} GB" -f $(if ($p) { $p.MainWindowTitle } else { 'no game' }), $smi, ($o.FreeVirtualMemory/1MB), ($o.FreePhysicalMemory/1MB), $(if ($p) { $p.PrivateMemorySize64/1GB } else { 0 })
}
function Get-Draws { $p = Get-GameWin; if ($p -and $p.MainWindowTitle -match '(\d+) draws/frame') { [int]$Matches[1] } else { 0 } }
# Presses A (Enter) until the world draws (>300 draws a frame) or the time runs out.
function Enter-Scene([int]$maxSec = 240) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $maxSec) {
    if ((Get-Draws) -gt 300) { return "in scene after $([int]((Get-Date)-$t).TotalSeconds) s" }
    if (-not (Get-GameWin)) { Start-Sleep 3; continue }
    Send-GameKey 0x0D 150 | Out-Null
    Start-Sleep 6
  }
  "timeout"
}
# Samples the window title's ms/frame n times, returns the median.
function Measure-Scene([int]$n = 8, [int]$every = 5) {
  $ms = @(); 1..$n | ForEach-Object { Start-Sleep $every; $p = Get-GameWin; if ($p -and $p.MainWindowTitle -match '([\d.]+) ms/frame (\d+) draws') { if ([int]$Matches[2] -gt 300) { $ms += [double]$Matches[1] } } }
  if ($ms.Count) { $s = $ms | Sort-Object; "median {0:N0} ms ({1:N1} fps), samples: {2}" -f $s[[int]($s.Count/2)], (1000/$s[[int]($s.Count/2)]), ($ms -join ' ') } else { "no samples in scene" }
}
function Start-Game([hashtable]$extra = @{}, [string]$exe = "C:\GTA VI v1.0.2.1\victory.exe", [string]$log = "$SP\run.log") {
  Get-Process victory,'!Play-GtaVI' -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
  $root = "C:\GTA VI v1.0.2.1"
  Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
  Get-Content "$root\Play-GtaVI.env" | Where-Object { $_ -match '^\s*VICTORY_\w+=' } | ForEach-Object { $k,$v = $_ -split '=',2; Set-Item "Env:$k" ([Environment]::ExpandEnvironmentVariables($v.Trim())) }
  $env:VICTORY_GAME_DIR = $root
  foreach ($k in $extra.Keys) { Set-Item "Env:$k" $extra[$k] }
  Start-Process -FilePath $exe -ArgumentList 'run',"`"$root\game_scarlett_master.exe`"",'--console','series-s','--execute' -WorkingDirectory $root -RedirectStandardError $log -RedirectStandardOutput "$log.out" | Out-Null
}
function Start-Play([string[]]$opts = @(), [string]$exe = "C:\GTA VI v1.0.2.1\victory.exe") {
  Get-Process victory -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
  Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
  "n`r`nn`r`nn`r`n" | Out-File -Encoding ascii "$SP\no.txt"
  Start-Process -FilePath $exe -ArgumentList (@('play') + $opts) -WorkingDirectory "C:\GTA VI v1.0.2.1" -RedirectStandardOutput "$SP\play_out.log" -RedirectStandardError "$SP\play_err.log" -RedirectStandardInput "$SP\no.txt" | Out-Null
}
function Test-Play([string]$label, [string[]]$opts = @(), [int]$n = 12) {
  Start-Play $opts; Start-Sleep 20
  $e = Enter-Scene 300; Start-Sleep 5
  "$label | $e | $(Measure-Scene $n 5) | $(Get-GameStat)"
}
# Runs the game, enters the scene, then reads the log's 5-second frame time
# lines for $sec seconds: the median of their medians and of their p95s.
function Test-Log([string]$label, [string[]]$opts = @(), [string]$exe = "C:\GTA VI v1.0.2.1\victory.exe", [int]$sec = 75) {
  Start-Play $opts $exe; Start-Sleep 20
  $e = Enter-Scene 300
  $from = (Get-Date).ToUniversalTime().AddSeconds(5); Start-Sleep ($sec + 5)
  $L = Get-ChildItem "$env:LOCALAPPDATA\victory\logs" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  $med = @(); $p95 = @()
  foreach ($line in (Get-Content $L.FullName | Select-String 'frame times:')) {
    $t = $line.Line -replace '\x1b\[[0-9;]*m',''
    if ($t -match '^(\S+)Z' -and ([datetime]::Parse($Matches[1]) -ge $from) -and $t -match 'median ([\d.]+) ms, p95 ([\d.]+)') { $med += [double]$Matches[1]; $p95 += [double]$Matches[2] }
  }
  $m = ($med | Sort-Object)[[int]($med.Count/2)]; $q = ($p95 | Sort-Object)[[int]($p95.Count/2)]
  "{0} | {1} | {2} windows: median {3:N1} ms ({4:N1} fps), p95 {5:N1} | {6}" -f $label, $e, $med.Count, $m, (1000/$m), $q, (Get-GameStat)
}
# Screenshots at fixed seconds after entering the scene.
function Shot-Series([string]$prefix, [string[]]$opts, [int[]]$at = @(10, 30, 50, 70)) {
  Start-Play $opts; Start-Sleep 20
  $e = Enter-Scene 300; $t0 = Get-Date
  foreach ($s in $at) { while (((Get-Date) - $t0).TotalSeconds -lt $s) { Start-Sleep -Milliseconds 200 }; Save-Shot "$prefix-$s" | Out-Null }
  "$prefix $e"
}
# VK: Enter 0x0D, Esc 0x1B, Backspace 0x08, Up 0x26, Down 0x28, Left 0x25, Right 0x27, Space 0x20
