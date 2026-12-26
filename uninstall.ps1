param(
    [string]$InstallDir = $(if ($env:VITA_INSTALL_DIR) { $env:VITA_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "vita\bin" }),
    [switch]$KeepConfig
)

$ErrorActionPreference = "Stop"

function Write-VitaBanner {
    Write-Host ""
    Write-Host " __   __ ___ _____  _   " -ForegroundColor Green
    Write-Host " \ \ / /|_ _|_   _|/_\  " -ForegroundColor Green
    Write-Host "  \ V /  | |  | | / _ \ " -ForegroundColor Cyan
    Write-Host "   \_/  |___| |_|/_/ \_\" -ForegroundColor Cyan
    Write-Host "  Uninstaller" -ForegroundColor DarkGray
    Write-Host ""
}

function Write-Ok {
    param([string]$Message, [string]$Detail = "")
    Write-Host "  [ok] " -ForegroundColor Green -NoNewline
    Write-Host $Message -NoNewline
    if ($Detail) {
        Write-Host " $Detail" -ForegroundColor DarkGray
    } else {
        Write-Host ""
    }
}

function Remove-VitaActivationLines {
    param([string]$ProfilePath)
    if (-not (Test-Path -Path $ProfilePath -PathType Leaf)) {
        return $false
    }
    $lines = Get-Content -Path $ProfilePath
    $filtered = @($lines | Where-Object { $_ -notmatch 'vita\s+activate' })
    if ($filtered.Count -ne $lines.Count) {
        Set-Content -Path $ProfilePath -Value $filtered -Encoding UTF8
        return $true
    }
    return $false
}

function Remove-FromPath {
    param([string]$TargetDir)
    $normalized = $TargetDir.TrimEnd('\')

    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($userPath) {
        $kept = @($userPath.Split(";") | Where-Object { $_ -ne "" -and $_.TrimEnd('\') -ne $normalized })
        [Environment]::SetEnvironmentVariable("Path", ($kept -join ";"), "User")
    }

    if ($env:Path) {
        $sessionKept = @($env:Path.Split(";") | Where-Object { $_ -ne "" -and $_.TrimEnd('\') -ne $normalized })
        $env:Path = $sessionKept -join ";"
    }
}

Write-VitaBanner

$vitaRoot = Split-Path -Parent $InstallDir
$targets = @(
    (Join-Path $InstallDir "vita.exe"),
    (Join-Path $InstallDir "vita.exe.old"),
    (Join-Path $InstallDir "vita-shim.exe"),
    (Join-Path $InstallDir "vita-shim.exe.old"),
    (Join-Path $env:USERPROFILE ".local\share\vita"),
    (Join-Path $env:USERPROFILE ".cache\vita")
)

if ($env:VITA_HOME) {
    $targets += (Join-Path $env:VITA_HOME "data")
    $targets += (Join-Path $env:VITA_HOME "cache")
    if (-not $KeepConfig) {
        $targets += (Join-Path $env:VITA_HOME "config")
    }
}

if (-not $KeepConfig) {
    $targets += (Join-Path $env:USERPROFILE ".config\vita")
}

$removed = @()
foreach ($item in ($targets | Select-Object -Unique)) {
    if ($item -and (Test-Path -Path $item)) {
        Remove-Item -Path $item -Recurse -Force
        $removed += $item
    }
}

if ((Test-Path -Path $InstallDir) -and (@(Get-ChildItem -Path $InstallDir -Force).Count -eq 0)) {
    Remove-Item -Path $InstallDir -Force
}

if ($vitaRoot -and (Split-Path -Leaf $vitaRoot) -eq "vita" -and (Test-Path -Path $vitaRoot) -and (@(Get-ChildItem -Path $vitaRoot -Force).Count -eq 0)) {
    Remove-Item -Path $vitaRoot -Force
}

Remove-FromPath -TargetDir $InstallDir

$profileCandidates = @(
    $PROFILE,
    (Join-Path $env:USERPROFILE "Documents\PowerShell\Microsoft.PowerShell_profile.ps1"),
    (Join-Path $env:USERPROFILE "Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1")
) | Where-Object { $_ } | Select-Object -Unique

$cleanedProfiles = @()
foreach ($profileFile in $profileCandidates) {
    if (Remove-VitaActivationLines -ProfilePath $profileFile) {
        $cleanedProfiles += $profileFile
    }
}

if ($removed.Count -eq 0 -and $cleanedProfiles.Count -eq 0) {
    Write-Host "  Vita was not installed." -ForegroundColor Yellow
} else {
    foreach ($entry in $removed) {
        Write-Ok "Removed" $entry
    }
    foreach ($profileFile in $cleanedProfiles) {
        Write-Ok "Cleaned profile" $profileFile
    }
    Write-Host ""
    Write-Host "  Vita has been uninstalled." -ForegroundColor Green
    Write-Host ""
}
