@echo off
rem Puts the new Gateway (this folder's target\release\runvil-gateway.exe)
rem in place of Workshop's own, for the owner to double-click (PLAN.md,
rem "Each time the owner tries the new Gateway"). It never ends a program:
rem if a Gateway is still running it stops and says so. The first time, it
rem keeps Workshop's own Gateway as runvil-gateway.exe.original, so
rem SWITCH-BACK-GATEWAY.cmd can put it back. It can also back up the .runvil
rem folder first, without its downloaded models. Only the owner runs this;
rem to try it out, SWAP_TEST_INSTALL and SWAP_TEST_HOME point it at
rem temporary folders instead of the real ones.
setlocal EnableExtensions
set "INSTALL=%LOCALAPPDATA%\Runvil"
set "HOMEDIR=%USERPROFILE%"
if defined SWAP_TEST_INSTALL set "INSTALL=%SWAP_TEST_INSTALL%"
if defined SWAP_TEST_HOME set "HOMEDIR=%SWAP_TEST_HOME%"
set "NEW=%~dp0target\release\runvil-gateway.exe"
set "OLD=%INSTALL%\runvil-gateway.exe"

echo.
echo Swap in the new Gateway
echo =======================
echo.
if not exist "%NEW%" (
  echo The new Gateway is not built yet: %NEW% is missing.
  goto :end
)
if not exist "%INSTALL%\" (
  echo Workshop's folder %INSTALL% is not there. Is Workshop installed?
  goto :end
)
tasklist /FI "IMAGENAME eq runvil-gateway.exe" /NH 2>nul | find /I "runvil-gateway.exe" >nul
if not errorlevel 1 (
  echo A Gateway is still running. In Workshop choose "Quit everything",
  echo check Task Manager shows no runvil-gateway.exe, then try again.
  goto :end
)

if not exist "%HOMEDIR%\.runvil\" goto :swap
choice /C YN /M "Back up your .runvil folder first (recommended before trying new settings work)"
if errorlevel 2 goto :swap
call :backup
if not defined BACKED_UP goto :end

:swap
if not exist "%INSTALL%\runvil-gateway.exe.original" (
  if exist "%OLD%" (
    ren "%OLD%" runvil-gateway.exe.original || (echo Could not keep Workshop's own Gateway. Nothing changed. & goto :end)
    echo Kept Workshop's own Gateway as runvil-gateway.exe.original.
  )
)
copy /Y "%NEW%" "%OLD%" >nul || (echo Could not copy the new Gateway in. Double-click SWITCH-BACK-GATEWAY.cmd to put Workshop's own back. & goto :end)
echo Done: the new Gateway is in place. Start Workshop to use it.
echo To go back, double-click SWITCH-BACK-GATEWAY.cmd.
goto :end

:backup
for /f %%T in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmm"') do set "STAMP=%%T"
set "BACKUP=%HOMEDIR%\.runvil-backup-%STAMP%"
echo Copying %HOMEDIR%\.runvil to %BACKUP%
echo (settings and records; downloaded models are left out, they can be many GB) ...
robocopy "%HOMEDIR%\.runvil" "%BACKUP%" /E /COPY:DAT /R:1 /W:1 /XD models /XF *.gguf *.part /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 (
  echo The backup did not finish. Nothing else was changed.
  exit /b 0
)
echo Backed up to %BACKUP%.
set "BACKED_UP=1"
exit /b 0

:end
echo.
if not defined SWAP_TEST_INSTALL pause
endlocal
