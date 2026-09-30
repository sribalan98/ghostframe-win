<#
.SYNOPSIS
    GhostFrame - Direct Run Script (Wrapper for test.ps1)
#>

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Mode = "",
    [switch]$Gui,
    [switch]$Test,
    [switch]$Cli,
    [switch]$Notepad,
    [switch]$Clean
)

$targetScript = Join-Path $PSScriptRoot "test.ps1"
& $targetScript @PSBoundParameters
