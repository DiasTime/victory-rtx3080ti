@echo off
rem VIctory-NVIDIA tuned for i5-13400F + RTX 3080 Ti + 32 GB RAM.
rem Series S profile with DLSS, the title's own 30 (never lower: --fps sets
rem the title's clock too, and at 15 the game ran at half speed), AMD FSR 3 frame generation 2x on top.
rem VICTORY_CARD_AWAKE=0: the fork's "keep the card awake" compute loop kept
rem this RTX 3080 Ti busy even on a black screen.
rem VICTORY_NATIVE_FPS_CAP=15: real frames at an even 15 (our side, not the
rem title's clock), so the screen gets an even 30 with frame generation:
rem 29-31 fps 96 % of the time, against 23-46 without it.
rem Note: settings saved in the F1 menu win over the ones below.
pushd "%~dp0"
"%~dp0victory.exe" play --series-s --framegen 2 --fg-type fsr --fps 30 --set VICTORY_CARD_AWAKE=0 --set VICTORY_NATIVE_FPS_CAP=15
