# Background recording: the game runs behind other windows, never needs focus.
# Keys go through VICTORY_KEYS_FILE (the layer reads them with or without focus),
# shots through PrintWindow(PW_RENDERFULLCONTENT) (works while covered, not minimized),
# and the game's own sound is muted in the mixer for the run (only test copies,
# never the root victory.exe the user plays with). Dot-source after g.ps1 and rec.ps1.
if (-not ('GB' -as [type])) {
Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Runtime.InteropServices;
public class GB {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
 // Gives the foreground back to a window (Alt tap: Windows lets a process that just had input do it).
 public static void Back(IntPtr w) { if (w == IntPtr.Zero) return; keybd_event(0x12,0,0,UIntPtr.Zero); keybd_event(0x12,0,2,UIntPtr.Zero); SetForegroundWindow(w); }
 public static void Bottom(IntPtr h) { SetWindowPos(h, new IntPtr(1), 0,0,0,0, 0x0001|0x0002|0x0010); }
 public static System.Drawing.Bitmap Shot(IntPtr h) {
  R r; GetWindowRect(h, out r); int w = r.Ri - r.L, ht = r.B - r.T; if (w <= 0 || ht <= 0) return null;
  var bmp = new System.Drawing.Bitmap(w, ht); using (var g = System.Drawing.Graphics.FromImage(bmp)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
  return bmp; }
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] public class MMDevEnumCo {}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMDevEnum { int EnumAudioEndpoints(); [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IMMDev dev); }
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMDev { [PreserveSig] int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
[Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ISessMgr2 { int GetAudioSessionControl(); int GetSimpleAudioVolume(); [PreserveSig] int GetSessionEnumerator(out ISessEnum e); }
[Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ISessEnum { [PreserveSig] int GetCount(out int n); [PreserveSig] int GetSession(int i, out ISessCtl2 s); }
[Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ISessCtl2 { int a1(); int a2(); int a3(); int a4(); int a5(); int a6(); int a7(); int a8(); int a9(); int b1(); int b2(); [PreserveSig] int GetProcessId(out uint pid); }
[Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ISimpleVol { int SetMasterVolume(); int GetMasterVolume(); [PreserveSig] int SetMute([MarshalAs(UnmanagedType.Bool)] bool m, ref Guid ctx); }
public static class Mixer {
 // Mutes (or unmutes) the sessions of one process on the default output; returns how many.
 public static int Mute(uint pid, bool mute) {
  var en = (IMMDevEnum)new MMDevEnumCo(); IMMDev dev; if (en.GetDefaultAudioEndpoint(0, 1, out dev) != 0) return -1;
  Guid iid = typeof(ISessMgr2).GUID; object o; if (dev.Activate(ref iid, 23, IntPtr.Zero, out o) != 0) return -1;
  ISessEnum se; if (((ISessMgr2)o).GetSessionEnumerator(out se) != 0) return -1;
  int n, done = 0; se.GetCount(out n); Guid none = Guid.Empty;
  for (int i = 0; i < n; i++) { ISessCtl2 s; se.GetSession(i, out s); uint p; s.GetProcessId(out p); if (p == pid) { ((ISimpleVol)s).SetMute(mute, ref none); done++; } }
  return done; }
}
"@
}

$global:KEYS = "$SP\keys.txt"
# The game opens the file to read it every 50 ms: retry a write that meets it.
function Send-KeyLine([string]$line) {
  for ($i = 0; $i -lt 20; $i++) {
    try { [IO.File]::AppendAllText($KEYS, "$line`r`n"); return } catch { Start-Sleep -Milliseconds 10 }
  }
}

function Start-PlayBg([string[]]$opts = @(), [string]$exe = "C:\GTA VI v1.0.2.1\base\victory.exe") {
  if ($exe -ieq "C:\GTA VI v1.0.2.1\victory.exe") { throw "use a test copy (base\, ports\), not the user's victory.exe" }
  $prev = [GB]::GetForegroundWindow()
  Get-Process victory -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
  Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
  Set-Content -Path $KEYS -Value '' -Encoding ascii
  "n`r`nn`r`nn`r`n" | Out-File -Encoding ascii "$SP\no.txt"
  # `play` drops VICTORY_* variables it does not know; --set passes them on.
  Start-Process -FilePath $exe -ArgumentList (@('play') + $opts + @('--set', "VICTORY_KEYS_FILE=$KEYS")) -WorkingDirectory "C:\GTA VI v1.0.2.1" -RedirectStandardOutput "$SP\play_out.log" -RedirectStandardError "$SP\play_err.log" -RedirectStandardInput "$SP\no.txt" | Out-Null
  # Wait for the game window, put it under the others, give the foreground back, mute it.
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt 60) {
    $p = Get-GameWin
    if ($p) {
      $h = $p.MainWindowHandle
      if ([GB]::IsIconic($h)) { [GB]::ShowWindow($h, 4) | Out-Null }   # SW_SHOWNOACTIVATE: shown, not focused
      [GB]::Bottom($h); [GB]::Back($prev)
      break
    }
    Start-Sleep -Milliseconds 300
  }
  $script:muted = $false
  for ($i = 0; $i -lt 40 -and -not $script:muted; $i++) {
    Start-Sleep 1
    $p = Get-Process victory -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($p -and [Mixer]::Mute([uint32]$p.Id, $true) -gt 0) { $script:muted = $true }
  }
  # Windows remembers a per-app mute; take it off again before the process ends.
}
function Stop-PlayBg {
  $p = Get-Process victory -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($p) { [Mixer]::Mute([uint32]$p.Id, $false) | Out-Null; Stop-Process -Id $p.Id -Force }
}
function Enter-SceneBg([int]$maxSec = 300) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $maxSec) {
    if ((Get-Draws) -gt 300) { return "in scene after $([int]((Get-Date)-$t).TotalSeconds) s" }
    if (Get-GameWin) { Send-KeyLine "Enter 0.15" }
    Start-Sleep 6
  }
  "timeout"
}
function Save-ShotBg([string]$file, [int]$width = 640) {
  $p = Get-GameWin; if (-not $p) { return $false }
  $bmp = [GB]::Shot($p.MainWindowHandle); if (-not $bmp) { return $false }
  $small = New-Object Drawing.Bitmap $bmp, $width, ([int]($width * $bmp.Height / $bmp.Width))
  $small.Save($file); $small.Dispose(); $bmp.Dispose(); $true
}

# The gameplay bench of rec.ps1 (Record-Walk), in the background.
function Record-WalkBg([string]$label, [string[]]$opts, [string]$exe = "C:\GTA VI v1.0.2.1\base\victory.exe", [int]$pre = 80, [int]$sec = 60) {
  $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
  $dir = "C:\GTA VI v1.0.2.1\records\$stamp-$label"
  New-Item -ItemType Directory -Force $dir | Out-Null
  Start-PlayBg $opts $exe; Start-Sleep 20
  $e = Enter-SceneBg 300
  Start-Sleep $pre
  $t0 = Get-Date; $from = $t0.ToUniversalTime(); $n = 0; $rows = @()
  $moves = @(@('W', 2.5), @('L', 0.6), @('W', 2.5), @('J', 0.9), @('D', 0.8), @('W', 3.0), @('J', 0.6), @('A', 0.8))
  $m = 0
  while (((Get-Date) - $t0).TotalSeconds -lt $sec) {
    $mv = $moves[$m % $moves.Count]; $m++
    Send-KeyLine ("{0} {1}" -f $mv[0], $mv[1])
    $until = (Get-Date).AddSeconds($mv[1])
    while ((Get-Date) -lt $until) {
      $p = Get-GameWin
      if ($p -and (Save-ShotBg ("{0}\{1:D4}.png" -f $dir, $n))) {
        $title = $p.MainWindowTitle; $fps = if ($title -match '([\d.]+) ms/frame') { $Matches[1] } else { '' }
        $rows += [pscustomobject]@{ n = $n; t = [math]::Round(((Get-Date) - $t0).TotalSeconds, 1); ms = $fps; title = $title }
        $n++
      }
      Start-Sleep -Milliseconds 450
    }
  }
  Stop-PlayBg
  $rows | Export-Csv "$dir\frames.csv" -NoTypeInformation -Encoding UTF8
  $L = Get-ChildItem "$env:LOCALAPPDATA\victory\logs" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  Copy-Item $L.FullName "$dir\run.log"
  $ft = @()
  foreach ($line in (Get-Content $L.FullName | Select-String 'frame times:')) {
    $x = $line.Line -replace '\x1b\[[0-9;]*m', ''
    if ($x -match '^(\S+)Z' -and ($d = [datetime]::Parse($Matches[1])) -ge $from -and $x -match 'median ([\d.]+) ms, p95 ([\d.]+), p99 ([\d.]+), longest ([\d.]+)') {
      $row = [pscustomobject]@{ t = [math]::Round(($d - $from).TotalSeconds, 1); median = [double]$Matches[1]; p95 = [double]$Matches[2]; p99 = [double]$Matches[3]; longest = [double]$Matches[4]; over50 = 0; over100 = 0 }
      if ($x -match '(\d+) over 50 ms, (\d+) over 100 ms') { $row.over50 = [int]$Matches[1]; $row.over100 = [int]$Matches[2] }
      $ft += $row
    }
  }
  $script:over = "over 50 ms: {0}, over 100 ms: {1}" -f ($ft | Measure-Object over50 -Sum).Sum, ($ft | Measure-Object over100 -Sum).Sum
  $ft | Export-Csv "$dir\frametimes.csv" -NoTypeInformation -Encoding UTF8
  if ($rows.Count) { Make-Sheets $dir $rows }; Make-Chart $dir $ft
  $med = @($ft | ForEach-Object median | Sort-Object); $p95 = @($ft | ForEach-Object p95 | Sort-Object); $lg = @($ft | ForEach-Object longest | Sort-Object)
  if (-not $med.Count) { return "$label | $e | $n shots | no frame lines | $dir" }
  "{0} | {1} | {2} shots | median {3} ms, p95 {4}, worst {5} | {6} | {7}" -f $label, $e, $n, $med[[int]($med.Count/2)], $p95[[int]($p95.Count/2)], $lg[-1], $script:over, $dir
}
