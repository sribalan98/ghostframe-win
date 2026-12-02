@echo off
setlocal EnableDelayedExpansion

echo =======================================================================
echo          GHOSTFRAME - 100%% Pure Rust Release Build Script
echo =======================================================================

cd /d "%~dp0"

rem 0. Close any currently running instances so binaries are not locked
taskkill /f /im ghostframe-gui.exe >nul 2>&1
taskkill /f /im ghostframe-test.exe >nul 2>&1
taskkill /f /im ghostframe-helper64.exe >nul 2>&1

rem 1. Ensure Cargo is available
where cargo.exe >nul 2>&1
if errorlevel 1 (
    echo [ERROR] cargo.exe not found! Install Rust via https://rustup.rs/
    exit /b 1
)

rem 2. Detect MSVC Build Tools via vswhere, else fallback to LLVM-MinGW (gnullvm)
set "USE_MSVC=0"
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if exist "%VSWHERE%" (
    for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2^>nul`) do (
        if exist "%%i\VC\Auxiliary\Build\vcvars64.bat" (
            set "VS_PATH=%%i"
            set "USE_MSVC=1"
        )
    )
)

if "!USE_MSVC!"=="1" (
    echo [1/2] Building Pure Rust Workspace ^(x86_64-pc-windows-msvc^)...
    where cl.exe >nul 2>&1
    if errorlevel 1 (
        call "!VS_PATH!\VC\Auxiliary\Build\vcvars64.bat" >nul
    )
    cargo build --release --workspace
    if errorlevel 1 (
        echo [ERROR] Cargo workspace build failed.
        exit /b 1
    )
    set "TARGET_OUT=%~dp0target\release"
) else (
    rem Refresh PATH from User/Machine registry in case LLVM-MinGW was recently installed
    for /f "usebackq delims=" %%p in (`powershell -NoProfile -Command "[Environment]::GetEnvironmentVariable('Path','User') + ';' + [Environment]::GetEnvironmentVariable('Path','Machine')"`) do set "PATH=%%p;%PATH%"

    where x86_64-w64-mingw32-clang.exe >nul 2>&1
    if errorlevel 1 (
        echo [ERROR] Neither MSVC Build Tools nor LLVM-MinGW ^(x86_64-w64-mingw32-clang.exe^) found!
        exit /b 1
    )
    for /f "usebackq delims=" %%c in (`where x86_64-w64-mingw32-clang.exe`) do set "MINGW_CLANG=%%c"

    echo [1/2] Building Pure Rust Workspace ^(x86_64-pc-windows-gnullvm^)...
    set "SELF_GCC=%USERPROFILE%\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe"
    if exist "!SELF_GCC!" set "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=!SELF_GCC!"
    set "CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=!MINGW_CLANG!"

    cargo +stable-x86_64-pc-windows-gnu build --release --workspace --target x86_64-pc-windows-gnullvm
    if errorlevel 1 (
        echo [ERROR] Cargo workspace build failed.
        exit /b 1
    )
    set "TARGET_OUT=%~dp0target\x86_64-pc-windows-gnullvm\release"
)

rem 3. Stage Release Binaries & Resources
echo [2/2] Staging Release Binaries ^& Signing...
set "RELEASE_DIR=%~dp0build\bin\Release"
if not exist "%RELEASE_DIR%" mkdir "%RELEASE_DIR%"

copy /y "%TARGET_OUT%\ghostframe-gui.exe" "%RELEASE_DIR%\ghostframe-gui.exe" >nul
copy /y "%TARGET_OUT%\ghostframe-helper64.exe" "%RELEASE_DIR%\ghostframe-helper64.exe" >nul
copy /y "%TARGET_OUT%\ghostframe-test.exe" "%RELEASE_DIR%\ghostframe-test.exe" >nul

if exist "%TARGET_OUT%\ghostframe_hook.dll" (
    copy /y "%TARGET_OUT%\ghostframe_hook.dll" "%RELEASE_DIR%\ghostframe-hook64.dll" >nul
    copy /y "%TARGET_OUT%\ghostframe_hook.dll" "%RELEASE_DIR%\ghostframe-payload64.dll" >nul
) else if exist "%TARGET_OUT%\libghostframe_hook.dll" (
    copy /y "%TARGET_OUT%\libghostframe_hook.dll" "%RELEASE_DIR%\ghostframe-hook64.dll" >nul
    copy /y "%TARGET_OUT%\libghostframe_hook.dll" "%RELEASE_DIR%\ghostframe-payload64.dll" >nul
)

if exist "%~dp0resources" (
    xcopy /e /i /y "%~dp0resources" "%RELEASE_DIR%\resources" >nul
)

rem 4. Apply Authenticode Code Signing
powershell -NoProfile -Command "try { $cert = Get-ChildItem -Path Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue | Where-Object { $_.Subject -like '*GhostFrame*' } | Select-Object -First 1; if (-not $cert) { $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=GhostFrame Project, O=GhostFrame, C=US' -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddYears(5) }; if ($cert) { @('ghostframe-gui.exe','ghostframe-helper64.exe','ghostframe-hook64.dll','ghostframe-payload64.dll','ghostframe-test.exe') | ForEach-Object { $p = Join-Path '%RELEASE_DIR%' $_; if (Test-Path $p) { Set-AuthenticodeSignature -Certificate $cert -FilePath $p -ErrorAction SilentlyContinue | Out-Null } }; Write-Host '[+] Binaries signed with GhostFrame Authenticode certificate.' -ForegroundColor Green } } catch { Write-Host '[!] Note: Code-signing skipped.' -ForegroundColor Yellow }"

echo.
echo =======================================================================
echo  100%% PURE RUST BUILD SUCCESSFUL!
echo  Output: build\bin\Release\ghostframe-gui.exe
echo =======================================================================
exit /b 0
