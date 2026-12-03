@echo off
rem SocioSim Control Deck launcher (Win11 Native)
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0sociosim.ps1" %*
