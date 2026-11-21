@echo off
rem Puts Workshop's own Gateway back (PLAN.md, "Switching back"), for the
rem owner to double-click: runvil-gateway.exe.original, kept by
rem SWAP-IN-NEW-GATEWAY.cmd, becomes runvil-gateway.exe again. It never ends
rem a program: if a Gateway is still running it stops and says so. Only the
rem owner runs this; to try it out, SWAP_TEST_INSTALL points it at a
rem temporary folder.
setlocal EnableExtensions
set "INSTALL=%LOCALAPPDATA%\Runvil"
if defined SWAP_TEST_INSTALL set "INSTALL=%SWAP_TEST_INSTALL%"
set "OLD=%INSTALL%\runvil-gateway.exe"
set "KEPT=%INSTALL%\runvil-gateway.exe.original"

echo.
echo Switch back to Workshop's own Gateway
echo =====================================
echo.
if not exist "%KEPT%" (
  echo There is no runvil-gateway.exe.original in %INSTALL%, so nothing to put back.
  goto :end
)
tasklist /FI "IMAGENAME eq runvil-gateway.exe" /NH 2>nul | find /I "runvil-gateway.exe" >nul
if not errorlevel 1 (
  echo A Gateway is still running. In Workshop choose "Quit everything",
  echo check Task Manager shows no runvil-gateway.exe, then try again.
  goto :end
)
if exist "%OLD%" del "%OLD%" || (echo Could not remove the new Gateway. Nothing changed. & goto :end)
ren "%KEPT%" runvil-gateway.exe || (echo Could not rename runvil-gateway.exe.original back. & goto :end)
echo Done: Workshop's own Gateway is back. Start Workshop to use it.
echo Your .runvil folder is as the new Gateway left it; a backup made by the
echo swap file is in your user folder as .runvil-backup-^<date^>.

:end
echo.
if not defined SWAP_TEST_INSTALL pause
endlocal
