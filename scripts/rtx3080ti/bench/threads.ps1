# Per-thread CPU use of victory.exe over a window, with thread names.
param([int]$seconds = 10)
if (-not ('TN2' -as [type])) {
Add-Type @"
using System; using System.Runtime.InteropServices;
public class TN2 {
 [DllImport("kernel32.dll")] public static extern IntPtr OpenThread(int access, bool inherit, int id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
 [DllImport("kernel32.dll")] public static extern int GetThreadDescription(IntPtr h, out IntPtr desc);
 [DllImport("kernel32.dll")] public static extern IntPtr LocalFree(IntPtr p);
 public static string Name(int id) {
   IntPtr h = OpenThread(0x0800, false, id); if (h == IntPtr.Zero) return "?";
   IntPtr d; string s = "";
   if (GetThreadDescription(h, out d) >= 0 && d != IntPtr.Zero) { s = Marshal.PtrToStringUni(d); LocalFree(d); }
   CloseHandle(h); return s;
 }
}
"@
}
$p = Get-Process victory
$a = @{}; foreach ($t in $p.Threads) { try { $a[$t.Id] = $t.TotalProcessorTime.TotalMilliseconds } catch {} }
$pf0 = (Get-Counter '\Memory\Pages Input/sec','\Memory\Page Faults/sec' -ErrorAction SilentlyContinue).CounterSamples
Start-Sleep $seconds
$p = Get-Process victory
$rows = foreach ($t in $p.Threads) { try { $d = $t.TotalProcessorTime.TotalMilliseconds - $a[$t.Id]; if ($d -gt 0) { [pscustomobject]@{ pct = [math]::Round($d / ($seconds * 10), 1); id = $t.Id; name = [TN2]::Name($t.Id) } } } catch {} }
"total CPU of victory: {0:N0}% of one core" -f (($rows | Measure-Object pct -Sum).Sum)
$rows | Sort-Object pct -Descending | Select-Object -First 25 | Format-Table -AutoSize | Out-String -Width 160
# by name group
$rows | Group-Object { $_.name -replace '[-_ ]?\d+$','' } | ForEach-Object { [pscustomobject]@{ group = $_.Name; threads = $_.Count; pct = [math]::Round(($_.Group | Measure-Object pct -Sum).Sum,1) } } | Sort-Object pct -Descending | Select-Object -First 15 | Format-Table -AutoSize | Out-String -Width 160
(Get-Counter '\Memory\Pages Input/sec','\Memory\Page Faults/sec','\Memory\Available MBytes' -SampleInterval 2 -ErrorAction SilentlyContinue).CounterSamples | ForEach-Object { "{0}: {1:N0}" -f ($_.Path -replace '.*\\memory\\',''), $_.CookedValue }
