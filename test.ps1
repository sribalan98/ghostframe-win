<#
.SYNOPSIS
    GhostFrame - Direct Test & Launch Script (No Rebuild)
.DESCRIPTION
    Launches GhostFrame binaries directly for testing without recompiling.
    Supports launching the GUI, the standalone CLI test verifier, or a test target.
.EXAMPLE
    .\test.ps1
    .\test.ps1 -Gui
    .\test.ps1 -Test
    .\test.ps1 -Notepad
    .\test.ps1 -Clean
#>

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet("gui", "test", "cli", "notepad", "clean", "all", "help")]
    [string]$Mode = "",

    [switch]$Gui,
    [switch]$Test,
    [switch]$Cli,
    [switch]$Notepad,
    [switch]$Clean
)

$ErrorActionPreference = "Stop"

# Resolve target mode if switches were used
if ($Gui) { $Mode = "gui" }
elseif ($Test -or $Cli) { $Mode = "test" }
elseif ($Notepad) { $Mode = "notepad" }
elseif ($Clean) { $Mode = "clean" }

function Show-Banner {
    Write-Host "=======================================================================" -ForegroundColor Cyan
    Write-Host "         GHOSTFRAME - Stream Capture Cloaker Test Runner               " -ForegroundColor Cyan
    Write-Host "=======================================================================" -ForegroundColor Cyan
}

function Find-BinaryDirectory {
    $candidates = @(
        (Join-Path $PSScriptRoot "build\bin\Release"),
        (Join-Path $PSScriptRoot "dist\GhostFrame-v1.0-win64"),
        (Join-Path $PSScriptRoot "build\bin\Debug"),
        (Join-Path $PSScriptRoot "build\bin")
    )

    foreach ($dir in $candidates) {
        $guiPath = Join-Path $dir "ghostframe-gui.exe"
        $testPath = Join-Path $dir "ghostframe-test.exe"
        if ((Test-Path $guiPath) -or (Test-Path $testPath)) {
            return $dir
        }
    }
    return $null
}

function Invoke-Cleanup {
    Write-Host "`n[*] Cleaning up any running GhostFrame processes & releasing locks..." -ForegroundColor Yellow
    $targets = @("ghostframe-gui", "ghostframe-test", "ghostframe-helper64", "hidder-gui", "hidder-test", "hidder-helper64")
    foreach ($proc in $targets) {
        $found = Get-Process -Name $proc -ErrorAction SilentlyContinue
        if ($found) {
            Write-Host "  -> Terminating $proc (PID: $($found.Id -join ', '))" -ForegroundColor DarkYellow
            $found | Stop-Process -Force -ErrorAction SilentlyContinue
        }
    }

    # Unlock DLL if held by any background process
    Get-Process -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            $locked = $_.Modules | Where-Object { $_.FileName -like "*ghostframe-payload64.dll*" -or $_.FileName -like "*hidder-payload64.dll*" }
            if ($locked) {
                Write-Host "  -> Releasing DLL lock held by: $($_.ProcessName) (PID: $($_.Id))" -ForegroundColor Red
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
    Write-Host "  [+] Cleanup completed." -ForegroundColor Green
}

Show-Banner

# Locate binaries
$binDir = Find-BinaryDirectory

if (-not $binDir) {
    Write-Host "`n[ERROR] No compiled GhostFrame binaries found!" -ForegroundColor Red
    Write-Host "  Looked in:" -ForegroundColor Red
    Write-Host "    - build\bin\Release\" -ForegroundColor Gray
    Write-Host "    - dist\GhostFrame-v1.0-win64\" -ForegroundColor Gray
    Write-Host "    - build\bin\Debug\" -ForegroundColor Gray
    Write-Host "`nPlease compile the project first using: .\build.ps1 or .\build.bat" -ForegroundColor Yellow
    exit 1
}

$guiExe     = Join-Path $binDir "ghostframe-gui.exe"
$testExe    = Join-Path $binDir "ghostframe-test.exe"
$helperExe  = Join-Path $binDir "ghostframe-helper64.exe"
$payloadDll = Join-Path $binDir "ghostframe-payload64.dll"

Write-Host "`n[+] Found binaries in: $binDir" -ForegroundColor Green
Write-Host "    GUI App:     $(if (Test-Path $guiExe) { '[Ready]' } else { '[Missing]' })" -ForegroundColor Gray
Write-Host "    Test CLI:    $(if (Test-Path $testExe) { '[Ready]' } else { '[Missing]' })" -ForegroundColor Gray
Write-Host "    Helper:      $(if (Test-Path $helperExe) { '[Ready]' } else { '[Missing]' })" -ForegroundColor Gray
Write-Host "    Payload DLL: $(if (Test-Path $payloadDll) { '[Ready]' } else { '[Missing]' })" -ForegroundColor Gray

# If mode is not specified on CLI, display interactive menu
if ([string]::IsNullOrWhiteSpace($Mode)) {
    Write-Host "`nSelect an option to run:" -ForegroundColor Yellow
    Write-Host "  [1] Launch GhostFrame GUI (ghostframe-gui.exe) [Default]" -ForegroundColor White
    Write-Host "  [2] Launch Standalone Interactive Test Verifier (ghostframe-test.exe)" -ForegroundColor White
    Write-Host "  [3] Quick Test: Open Test Notepad + Launch GUI" -ForegroundColor White
    Write-Host "  [4] Release Process & DLL Locks" -ForegroundColor White
    Write-Host "  [Q] Exit" -ForegroundColor White
    
    $choice = Read-Host "`nEnter choice [1-4, Q] (Default: 1)"
    if ([string]::IsNullOrWhiteSpace($choice)) { $choice = "1" }
    
    switch ($choice.ToUpper().Trim()) {
        "1" { $Mode = "gui" }
        "2" { $Mode = "test" }
        "3" { $Mode = "notepad" }
        "4" { $Mode = "clean" }
        "Q" { exit 0 }
        default { $Mode = "gui" }
    }
}

switch ($Mode.ToLower()) {
    "clean" {
        Invoke-Cleanup
    }
    "test" {
        if (-not (Test-Path $testExe)) {
            Write-Host "`n[ERROR] ghostframe-test.exe not found in $binDir" -ForegroundColor Red
            exit 1
        }
        Write-Host "`n[*] Starting GhostFrame Standalone Test Verifier..." -ForegroundColor Cyan
        Push-Location $binDir
        try {
            & $testExe
        } finally {
            Pop-Location
        }
    }
    "cli" {
        if (-not (Test-Path $testExe)) {
            Write-Host "`n[ERROR] ghostframe-test.exe not found in $binDir" -ForegroundColor Red
            exit 1
        }
        Write-Host "`n[*] Starting GhostFrame Standalone Test Verifier..." -ForegroundColor Cyan
        Push-Location $binDir
        try {
            & $testExe
        } finally {
            Pop-Location
        }
    }
    "notepad" {
        if (-not (Test-Path $guiExe)) {
            Write-Host "`n[ERROR] ghostframe-gui.exe not found in $binDir" -ForegroundColor Red
            exit 1
        }
        Write-Host "`n[*] Spawning test Notepad instance..." -ForegroundColor Cyan
        $npProc = Start-Process "notepad.exe" -PassThru
        Start-Sleep -Milliseconds 800
        
        Write-Host "[+] Test Notepad running with PID: $($npProc.Id)" -ForegroundColor Green
        Write-Host "[*] Launching GhostFrame GUI..." -ForegroundColor Cyan
        Push-Location $binDir
        try {
            Start-Process -FilePath $guiExe -WorkingDirectory $binDir
        } finally {
            Pop-Location
        }
        Write-Host "[+] GhostFrame GUI launched successfully." -ForegroundColor Green
        Write-Host "    Tip: Select 'notepad' in GhostFrame and click 'Hide' to test exclusion with Win+Shift+S!" -ForegroundColor Yellow
    }
    default {
        # GUI
        if (-not (Test-Path $guiExe)) {
            Write-Host "`n[ERROR] ghostframe-gui.exe not found in $binDir" -ForegroundColor Red
            exit 1
        }
        Write-Host "`n[*] Launching GhostFrame GUI..." -ForegroundColor Cyan
        Push-Location $binDir
        try {
            Start-Process -FilePath $guiExe -WorkingDirectory $binDir
        } finally {
            Pop-Location
        }
        Write-Host "[+] GhostFrame GUI launched successfully." -ForegroundColor Green
    }
}
