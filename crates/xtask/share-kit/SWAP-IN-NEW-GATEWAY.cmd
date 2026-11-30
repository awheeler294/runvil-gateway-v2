@echo off
rem Puts the new Gateway (the runvil-gateway.exe beside this file) in place
rem of Runvil's own, for the Runvil Gateway Share Kit. It never ends a
rem program: if Runvil's Gateway still runs it stops and says so. The first
rem time, it keeps Runvil's own Gateway as runvil-gateway.exe.original, so
rem SWITCH-BACK-GATEWAY.cmd can put it back. It can also back up the .runvil
rem folder first, without its downloaded models. To try it out,
rem SWAP_TEST_INSTALL and SWAP_TEST_HOME point it at temporary folders
rem instead of the real ones.
setlocal EnableExtensions
set "INSTALL=%LOCALAPPDATA%\Runvil"
set "HOMEDIR=%USERPROFILE%"
if defined SWAP_TEST_INSTALL set "INSTALL=%SWAP_TEST_INSTALL%"
if defined SWAP_TEST_HOME set "HOMEDIR=%SWAP_TEST_HOME%"
set "NEW=%~dp0runvil-gateway.exe"
set "OLD=%INSTALL%\runvil-gateway.exe"
setlocal EnableDelayedExpansion

echo.
echo Swap in the new Gateway
echo =======================
echo.
if not exist "%NEW%" (
  echo The new Gateway is not here: !NEW! is missing.
  echo Unpack the whole zip first, then double-click this file again.
  goto :end
)
if not exist "%OLD%" (
  echo Runvil is not installed: !OLD! is not there.
  echo Nothing was changed.
  goto :end
)
call :installed_running
if not defined RUNNING goto :not_running
echo The Gateway in Runvil's folder is still running ^(or its file is in
echo use^). Quit it from the
echo Runvil tray icon ^(right-click it, then Quit^), close Workshop, then try
echo again.
goto :end
:not_running

if not exist "%HOMEDIR%\.runvil\" goto :swap
choice /C YN /M "Back up your .runvil folder first (recommended)"
if errorlevel 2 goto :swap
call :backup
if not defined BACKED_UP goto :end

:swap
call :check_new
if defined ISNEW goto :copy
if not exist "%INSTALL%\runvil-gateway.exe.original" goto :keep
rem Runvil's own Gateway was updated since the last swap: it replaces the kept
rem one, and the old kept one stays until the rename has worked.
ren "%INSTALL%\runvil-gateway.exe.original" runvil-gateway.exe.previous || (echo Could not keep Runvil's updated Gateway. Nothing changed. & goto :end)
ren "%OLD%" runvil-gateway.exe.original || (ren "%INSTALL%\runvil-gateway.exe.previous" runvil-gateway.exe.original & echo Could not keep Runvil's updated Gateway. Nothing changed. & goto :end)
del "%INSTALL%\runvil-gateway.exe.previous"
echo Kept Runvil's updated Gateway as runvil-gateway.exe.original.
goto :copy
:keep
ren "%OLD%" runvil-gateway.exe.original || (echo Could not keep Runvil's own Gateway. Nothing changed. & goto :end)
echo Kept Runvil's own Gateway as runvil-gateway.exe.original.
:copy
copy /Y "%NEW%" "%OLD%" >nul || (echo Could not copy the new Gateway in. Double-click SWITCH-BACK-GATEWAY.cmd to put Runvil's own back. & goto :end)
echo Done: the new Gateway is in place. Start Workshop to use it.
echo To go back, quit Runvil from the tray icon and double-click
echo SWITCH-BACK-GATEWAY.cmd.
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
rem Sets RUNNING while Runvil's runvil-gateway.exe (OLD) is running: a
rem running program's file cannot be opened for writing, however its path
rem is written. If the file cannot be checked at all, it counts as running.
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
