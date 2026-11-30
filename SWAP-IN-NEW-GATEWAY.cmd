@echo off
rem Puts the new Gateway (this folder's target\release\runvil-gateway.exe)
rem in place of Workshop's own, for the owner to double-click (PLAN.md,
rem "Each time the owner tries the new Gateway"). It never ends a program:
rem if the Gateway in Workshop's folder still runs it stops and says so
rem (test Gateways elsewhere are left alone). The first time, it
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
setlocal EnableDelayedExpansion

echo.
echo Swap in the new Gateway
echo =======================
echo.
if not exist "%NEW%" (
  echo The new Gateway is not built yet: !NEW! is missing.
  goto :end
)
if not exist "%INSTALL%\" (
  echo Workshop's folder !INSTALL! is not there. Is Workshop installed?
  goto :end
)
call :installed_running
if not defined RUNNING goto :not_running
echo The Gateway in Workshop's folder is still running ^(or its file is in
echo use^). Quit it from the
echo Runvil tray icon ^(right-click it, then Quit^), then try again.
echo Any other runvil-gateway.exe in Task Manager is a test Gateway from the
echo gateway-v2 folder: leave them running, they are not in the way.
goto :end
:not_running

if not exist "%HOMEDIR%\.runvil\" goto :swap
choice /C YN /M "Back up your .runvil folder first (recommended before trying new settings work)"
if errorlevel 2 goto :swap
call :backup
if not defined BACKED_UP goto :end

:swap
call :check_new
if defined ISNEW goto :copy
if not exist "%INSTALL%\runvil-gateway.exe.original" goto :keep
rem Workshop's own Gateway was updated since the last swap: it replaces the kept
rem one, and the old kept one stays until the rename has worked.
ren "%INSTALL%\runvil-gateway.exe.original" runvil-gateway.exe.previous || (echo Could not keep Workshop's updated Gateway. Nothing changed. & goto :end)
ren "%OLD%" runvil-gateway.exe.original || (ren "%INSTALL%\runvil-gateway.exe.previous" runvil-gateway.exe.original & echo Could not keep Workshop's updated Gateway. Nothing changed. & goto :end)
del "%INSTALL%\runvil-gateway.exe.previous"
echo Kept Workshop's updated Gateway as runvil-gateway.exe.original.
goto :copy
:keep
if not exist "%OLD%" goto :copy
ren "%OLD%" runvil-gateway.exe.original || (echo Could not keep Workshop's own Gateway. Nothing changed. & goto :end)
echo Kept Workshop's own Gateway as runvil-gateway.exe.original.
:copy
copy /Y "%NEW%" "%OLD%" >nul || (echo Could not copy the new Gateway in. Double-click SWITCH-BACK-GATEWAY.cmd to put Workshop's own back. & goto :end)
echo Done: the new Gateway is in place. Start Workshop to use it.
echo To go back, double-click SWITCH-BACK-GATEWAY.cmd.
goto :end

:backup
for /f %%T in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmm"') do set "STAMP=%%T"
set "BACKUP=%HOMEDIR%\.runvil-backup-%STAMP%"
echo Copying !HOMEDIR!\.runvil to !BACKUP!
echo (settings and records; downloaded models are left out, they can be many GB) ...
robocopy "%HOMEDIR%\.runvil" "%BACKUP%" /E /COPY:DAT /R:1 /W:1 /XD models /XF *.gguf *.part /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 (
  echo The backup did not finish. Nothing else was changed.
  exit /b 0
)
echo Backed up to !BACKUP!.
set "BACKED_UP=1"
exit /b 0

:installed_running
rem Sets RUNNING while Workshop's runvil-gateway.exe (OLD) is running: a
rem running program's file cannot be opened for writing, however its path
rem is written. Test Gateways run under the same name from this folder's target
rem folder: they are left out, and never ended
rem (KNOWN-PROBLEMS.md, the connection resets of 2026-11-24). If the file
rem cannot be checked at all, it counts as running.
set "RUNNING="
powershell -NoProfile -Command "try { if (Test-Path -LiteralPath $env:OLD) { [IO.File]::Open($env:OLD, 'Open', 'ReadWrite', 'None').Close() }; exit 0 } catch { exit 1 }"
if errorlevel 1 set "RUNNING=1"
exit /b 0

:check_new
rem Sets ISNEW when Workshop's installed runvil-gateway.exe (OLD) carries the
rem new Gateway's mark text (read as a file, never run): without it, it is
rem Workshop's own, perhaps updated since the swap.
set "ISNEW="
if exist "%OLD%" findstr /m /c:"runvil-gateway-v2 swap mark 5f0c9e2a-8b14-4d6e-a3c7-91d2e6b04f38" "%OLD%" >nul && set "ISNEW=1"
exit /b 0

:end
echo.
if not defined SWAP_TEST_INSTALL pause
endlocal
