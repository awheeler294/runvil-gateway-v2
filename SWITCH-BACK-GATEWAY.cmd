@echo off
rem Puts Workshop's own Gateway back (PLAN.md, "Switching back"), for the
rem owner to double-click: runvil-gateway.exe.original, kept by
rem SWAP-IN-NEW-GATEWAY.cmd, becomes runvil-gateway.exe again. It never ends
rem a program: if the Gateway in Workshop's folder still runs it stops and
rem says so (test Gateways elsewhere are left alone). Only the
rem owner runs this; to try it out, SWAP_TEST_INSTALL points it at a
rem temporary folder.
setlocal EnableExtensions
set "INSTALL=%LOCALAPPDATA%\Runvil"
if defined SWAP_TEST_INSTALL set "INSTALL=%SWAP_TEST_INSTALL%"
set "OLD=%INSTALL%\runvil-gateway.exe"
set "KEPT=%INSTALL%\runvil-gateway.exe.original"
setlocal EnableDelayedExpansion

echo.
echo Switch back to Workshop's own Gateway
echo =====================================
echo.
if not exist "%KEPT%" (
  echo There is no runvil-gateway.exe.original in !INSTALL!, so nothing to put back.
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
if not exist "%OLD%" goto :go_back
call :check_new
if defined ISNEW goto :go_back
echo Workshop's own Gateway is already in use ^(it was updated since the swap^).
echo Nothing was changed.
goto :end
:go_back
if exist "%OLD%" del "%OLD%" || (echo Could not remove the new Gateway. Nothing changed. & goto :end)
ren "%KEPT%" runvil-gateway.exe || (echo Could not rename runvil-gateway.exe.original back. & goto :end)
echo Done: Workshop's own Gateway is back. Start Workshop to use it.
echo Your .runvil folder is as the new Gateway left it; a backup made by the
echo swap file is in your user folder as .runvil-backup-^<date^>.
goto :end

:installed_running
rem Sets RUNNING while Workshop's runvil-gateway.exe (OLD) is running: a
rem running program's file cannot be opened for writing, however its path
rem is written. Test Gateways run under the same name from gateway-v2's target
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
