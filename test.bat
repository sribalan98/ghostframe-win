@echo off
setlocal enabledelayedexpansion

echo =======================================================================
echo          GHOSTFRAME - Stream Capture Cloaker Test Runner               
echo =======================================================================

set "ROOT_DIR=%~dp0"
set "BIN_DIR="

rem Check standard binary output paths
if exist "%ROOT_DIR%build\bin\Release\ghostframe-gui.exe" (
    set "BIN_DIR=%ROOT_DIR%build\bin\Release"
) else if exist "%ROOT_DIR%dist\GhostFrame-v1.0-win64\ghostframe-gui.exe" (
    set "BIN_DIR=%ROOT_DIR%dist\GhostFrame-v1.0-win64"
) else if exist "%ROOT_DIR%build\bin\Debug\ghostframe-gui.exe" (
    set "BIN_DIR=%ROOT_DIR%build\bin\Debug"
) else if exist "%ROOT_DIR%build\bin\ghostframe-gui.exe" (
    set "BIN_DIR=%ROOT_DIR%build\bin"
)

if "%BIN_DIR%"=="" (
    echo [ERROR] No compiled GhostFrame binaries found!
    echo   Please run build.bat or build.ps1 first to compile the project.
    echo.
    pause
    exit /b 1
)

echo [+] Located binaries in: %BIN_DIR%
echo.

rem Check command line argument
set "ARG=%~1"
if /i "%ARG%"=="gui" goto :RUN_GUI
if /i "%ARG%"=="test" goto :RUN_TEST
if /i "%ARG%"=="cli" goto :RUN_TEST
if /i "%ARG%"=="notepad" goto :RUN_NOTEPAD
if /i "%ARG%"=="clean" goto :RUN_CLEAN

:MENU
echo Select an option to run:
echo   [1] Launch GhostFrame GUI (ghostframe-gui.exe) [Default]
echo   [2] Launch Standalone Interactive Test Verifier (ghostframe-test.exe)
echo   [3] Quick Test: Open Test Notepad + Launch GUI
echo   [4] Release Process ^& DLL Locks
echo   [Q] Exit
echo.

set "CHOICE=1"
set /p "CHOICE=Enter choice [1-4, Q] (Default: 1): "

if /i "%CHOICE%"=="1" goto :RUN_GUI
if /i "%CHOICE%"=="2" goto :RUN_TEST
if /i "%CHOICE%"=="3" goto :RUN_NOTEPAD
if /i "%CHOICE%"=="4" goto :RUN_CLEAN
if /i "%CHOICE%"=="q" goto :EXIT
goto :RUN_GUI

:RUN_GUI
echo.
echo [*] Launching GhostFrame GUI...
cd /d "%BIN_DIR%"
start "" "ghostframe-gui.exe"
goto :EXIT

:RUN_TEST
echo.
if not exist "%BIN_DIR%\ghostframe-test.exe" (
    echo [ERROR] ghostframe-test.exe not found in %BIN_DIR%
    pause
    exit /b 1
)
echo [*] Starting GhostFrame Standalone Test Verifier...
cd /d "%BIN_DIR%"
ghostframe-test.exe
goto :EXIT

:RUN_NOTEPAD
echo.
echo [*] Spawning test Notepad instance...
start "" notepad.exe
timeout /t 1 /nobreak >nul
echo [*] Launching GhostFrame GUI...
cd /d "%BIN_DIR%"
start "" "ghostframe-gui.exe"
echo [+] Running! Test cloaking Notepad using GhostFrame and Win+Shift+S.
goto :EXIT

:RUN_CLEAN
echo.
echo [*] Cleaning up running GhostFrame processes...
taskkill /f /im ghostframe-gui.exe >nul 2>&1
taskkill /f /im ghostframe-test.exe >nul 2>&1
taskkill /f /im ghostframe-helper64.exe >nul 2>&1
taskkill /f /im hidder-gui.exe >nul 2>&1
taskkill /f /im hidder-test.exe >nul 2>&1
taskkill /f /im hidder-helper64.exe >nul 2>&1
echo [+] Cleanup completed.
goto :EXIT

:EXIT
cd /d "%ROOT_DIR%"
endlocal
