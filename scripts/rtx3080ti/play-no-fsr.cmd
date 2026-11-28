@echo off
rem VIctory-NVIDIA tuned for i5-13400F + RTX 3080 Ti + 32 GB RAM.
rem Series S profile with DLSS, no frame generation (no FSR judder),
rem capped at the title's own 30 (menus would otherwise run at 140+ and
rem the card's coils whine). In the world about 13-17 frames a second.
rem Note: settings saved in the F1 menu win over the ones below.
pushd "%~dp0"
"%~dp0victory.exe" play --series-s --fps 30 --set VICTORY_CARD_AWAKE=0
