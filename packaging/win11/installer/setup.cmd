@echo off
rem ===========================================================================
rem  SocioSim Win11 bootloader (IExpress entry point)
rem  Stages payload out of IExpress temp dir and launches install.ps1 in
rem  Windows Terminal for true-color ANSI art & CJK width fidelity.
rem ===========================================================================
setlocal
chcp 65001 >nul
title SocioSim // Bootloader
echo.
echo   [ SOCIOSIM ]  initializing quantum bootloader ...
set "STAGE=%TEMP%\SocioSim-Setup-%RANDOM%%RANDOM%"
mkdir "%STAGE%" >nul 2>&1
copy /y "%~dp0*.*" "%STAGE%\" >nul
if errorlevel 1 (
  echo   [ FAIL ]  cannot stage payload to %STAGE%
  pause
  exit /b 1
)

where wt.exe >nul 2>&1
if %errorlevel%==0 (
  start "" wt.exe -w new --title "SocioSim Installer" powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%STAGE%\install.ps1" %*
) else (
  powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%STAGE%\install.ps1" %*
)
endlocal
exit /b 0
