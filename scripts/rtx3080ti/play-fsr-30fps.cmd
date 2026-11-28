@echo off
rem VIctory-NVIDIA tuned for i5-13400F + RTX 3080 Ti + 32 GB RAM.
rem Series S profile with DLSS, 15 native frames a second held steady,
rem AMD FSR 3 frame generation 2x on top: about 30 frames a second shown.
rem VICTORY_CARD_AWAKE=0: the fork's "keep the card awake" compute loop kept
rem this RTX 3080 Ti busy even on a black screen.
rem Note: settings saved in the F1 menu win over the ones below.
pushd "%~dp0"
"%~dp0victory.exe" play --series-s --framegen 2 --fg-type fsr --fps 15 --set VICTORY_CARD_AWAKE=0
