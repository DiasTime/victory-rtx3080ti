# usage: seq.ps1 <out file> <label|exe|sets> ...   (sets ;-separated, '-' for none)
param([string]$out, [Parameter(ValueFromRemainingArguments=$true)][string[]]$runs)
. 'C:\GTA VI v1.0.2.1\tools\bench\g.ps1'
. 'C:\GTA VI v1.0.2.1\tools\bench\rec.ps1'
. 'C:\GTA VI v1.0.2.1\tools\bench\bg.ps1'
foreach ($r in $runs) {
  $label, $exe, $sets = $r -split '\|'
  $o = @('--series-s','--fps','30','--set','VICTORY_CARD_AWAKE=0')
  foreach ($kv in ($sets -split ';')) { if ($kv -and $kv -ne '-') { $o += @('--set', $kv) } }
  try { (Record-WalkBg $label $o $exe) | Add-Content $out } catch { "$label | ERROR $_" | Add-Content $out }
}
'DONE' | Add-Content $out
