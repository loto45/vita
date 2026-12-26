param(
    [string]$Version = $(if ($env:VITA_VERSION) { $env:VITA_VERSION } else { "latest" }),
    [string]$Repo = $(if ($env:VITA_REPO) { $env:VITA_REPO } else { "loto45/vita" }),
    [string]$InstallDir = $(if ($env:VITA_INSTALL_DIR) { $env:VITA_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "vita\bin" }),
    [switch]$Activate,
    [switch]$NoModifyPath
)

$ErrorActionPreference = "Stop"

function Resolve-Target {
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    switch ($arch) {
        "X64" { return "x86_64-pc-windows-msvc" }
        "Arm64" { return "aarch64-pc-windows-msvc" }
        default { throw "Unsupported Windows architecture: $arch" }
    }
}

function Resolve-Tag {
    param([string]$RequestedVersion, [string]$Repository)
    if ($RequestedVersion -ne "latest") {
        if ($RequestedVersion.StartsWith("v")) {
            return $RequestedVersion
        }
        return "v$RequestedVersion"
    }
    $headers = @{ "User-Agent" = "vita-installer" }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repository/releases/latest" -Headers $headers
    if (-not $release.tag_name) {
        throw "Unable to resolve latest release tag from $Repository"
    }
    return $release.tag_name
}

function Get-ExpectedHash {
    param([string]$SumsPath, [string]$AssetName)
    foreach ($line in Get-Content -Path $SumsPath) {
        $trimmed = $line.Trim()
        if (-not $trimmed) { continue }
        $parts = $trimmed -split '\s+'
        if ($parts.Length -lt 2) { continue }
        $name = $parts[1].TrimStart('*').TrimStart('./')
        if ($name -eq $AssetName) {
            return $parts[0].ToLowerInvariant()
        }
    }
    return $null
}

$target = Resolve-Target
$tag = Resolve-Tag -RequestedVersion $Version -Repository $Repo
$asset = "vita-$tag-$target.zip"
$baseUrl = "https://github.com/$Repo/releases/download/$tag"

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("vita-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null

try {
    $archivePath = Join-Path $tempDir $asset
    $sumsPath = Join-Path $tempDir "SHA256SUMS.txt"
    $unpackDir = Join-Path $tempDir "unpack"

    Write-Host "Downloading $asset..."
    Invoke-WebRequest -Uri "$baseUrl/$asset" -OutFile $archivePath -Headers @{ "User-Agent" = "vita-installer" }
    Invoke-WebRequest -Uri "$baseUrl/SHA256SUMS.txt" -OutFile $sumsPath -Headers @{ "User-Agent" = "vita-installer" }

    $expected = Get-ExpectedHash -SumsPath $sumsPath -AssetName $asset
    if (-not $expected) {
        throw "Missing checksum entry for $asset"
    }

    $actual = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for $asset"
    }

    Expand-Archive -Path $archivePath -DestinationPath $unpackDir -Force
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

    $installed = 0
    foreach ($binName in @("vita.exe", "vita-shim.exe")) {
        $match = Get-ChildItem -Path $unpackDir -Recurse -Filter $binName | Select-Object -First 1
        if ($match) {
            Copy-Item -Path $match.FullName -Destination (Join-Path $InstallDir $binName) -Force
            $installed++
        }
    }

    if ($installed -eq 0) {
        throw "Release archive did not contain vita binaries"
    }

    if (-not $NoModifyPath) {
        $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
        $entries = @()
        if ($userPath) {
            $entries = $userPath.Split(";") | Where-Object { $_ -ne "" }
        }
        if (-not ($entries -contains $InstallDir)) {
            $newPath = ($entries + $InstallDir) -join ";"
            [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        }
    }

    Write-Host "Installed vita $tag into $InstallDir"

    if ($Activate) {
        & (Join-Path $InstallDir "vita.exe") setup --shell pwsh
    } else {
        Write-Host "Next step: run 'vita setup --shell pwsh' in a new terminal"
    }
} finally {
    Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}
