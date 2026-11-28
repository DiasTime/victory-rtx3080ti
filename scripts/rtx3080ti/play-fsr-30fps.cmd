@echo off
rem VIctory-NVIDIA tuned for i5-13400F + RTX 3080 Ti + 32 GB RAM.
rem Series S profile with DLSS, the title's own 30 (never lower: --fps sets
rem the title's clock too, and at 15 the game ran at half speed), AMD FSR 3 frame generation 2x on top.
rem VICTORY_CARD_AWAKE=0: the fork's "keep the card awake" compute loop kept
rem this RTX 3080 Ti busy even on a black screen.
rem Note: settings saved in the F1 menu win over the ones below.
pushd "%~dp0"
"%~dp0victory.exe" play --series-s --framegen 2 --fg-type fsr --fps 30 --set VICTORY_CARD_AWAKE=0
