param(
    [string]$Version = $(if ($env:VITA_VERSION) { $env:VITA_VERSION } else { "latest" }),
    [string]$Repo = $(if ($env:VITA_REPO) { $env:VITA_REPO } else { "loto45/vita" }),
    [string]$InstallDir = $(if ($env:VITA_INSTALL_DIR) { $env:VITA_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "vita\bin" }),
    [switch]$Activate,
    [switch]$NoModifyPath
)

$ErrorActionPreference = "Stop"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
}

function Write-VitaBanner {
    Write-Host ""
    Write-Host " __   __ ___ _____  _   " -ForegroundColor Green
    Write-Host " \ \ / /|_ _|_   _|/_\  " -ForegroundColor Green
    Write-Host "  \ V /  | |  | | / _ \ " -ForegroundColor Cyan
    Write-Host "   \_/  |___| |_|/_/ \_\" -ForegroundColor Cyan
    Write-Host "  Fast runtime, environment & task manager" -ForegroundColor DarkGray
    Write-Host ""
}

function Write-Step {
    param([string]$Message, [string]$Detail = "")
    Write-Host "  -> " -ForegroundColor Cyan -NoNewline
    Write-Host $Message -NoNewline
    if ($Detail) {
        Write-Host " $Detail" -ForegroundColor DarkGray
    } else {
        Write-Host ""
    }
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

function Resolve-Target {
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    switch ($arch) {
        "X64" { return "x86_64-pc-windows-msvc" }
        "Arm64" { return "aarch64-pc-windows-msvc" }
        default { throw "Unsupported Windows architecture: $arch" }
    }
}

function Get-HttpStatusCode {
    param($ErrorRecord)
    if ($ErrorRecord.Exception.Response -and $ErrorRecord.Exception.Response.StatusCode) {
        return [int]$ErrorRecord.Exception.Response.StatusCode
    }
    return $null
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
    $uri = "https://api.github.com/repos/$Repository/releases/latest"

    try {
        $release = Invoke-RestMethod -Uri $uri -Headers $headers
    } catch {
        $status = Get-HttpStatusCode $_
        if ($status -eq 404) {
            throw "No published GitHub Release was found for '$Repository' yet. Check https://github.com/$Repository/releases or build from source with Cargo."
        }
        throw "Failed to query latest release for '$Repository' ($uri): $($_.Exception.Message)"
    }

    if (-not $release.tag_name) {
        throw "GitHub Release response for '$Repository' did not include a tag_name."
    }
    return $release.tag_name
}

function Download-ReleaseFile {
    param([string]$Uri, [string]$OutFile, [string]$Label)
    try {
        Invoke-WebRequest -Uri $Uri -OutFile $OutFile -Headers @{ "User-Agent" = "vita-installer" }
    } catch {
        $status = Get-HttpStatusCode $_
        if ($status -eq 404) {
            throw "Release asset '$Label' was not found at $Uri. Verify that this release exists and includes binaries for your platform."
        }
        throw "Failed to download '$Label' from ${Uri}: $($_.Exception.Message)"
    }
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

Write-VitaBanner

$target = Resolve-Target
Write-Step "Resolving release" "($Repo, $target)"
$tag = Resolve-Tag -RequestedVersion $Version -Repository $Repo
$asset = "vita-$tag-$target.zip"
$baseUrl = "https://github.com/$Repo/releases/download/$tag"

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("vita-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null

try {
    $archivePath = Join-Path $tempDir $asset
    $sumsPath = Join-Path $tempDir "SHA256SUMS.txt"
    $unpackDir = Join-Path $tempDir "unpack"

    Write-Step "Downloading" $asset
    Download-ReleaseFile -Uri "$baseUrl/$asset" -OutFile $archivePath -Label $asset
    Download-ReleaseFile -Uri "$baseUrl/SHA256SUMS.txt" -OutFile $sumsPath -Label "SHA256SUMS.txt"

    $expected = Get-ExpectedHash -SumsPath $sumsPath -AssetName $asset
    if (-not $expected) {
        throw "Missing checksum entry for $asset"
    }

    $actual = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for $asset"
    }
    Write-Ok "Verified SHA-256 checksum"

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
    Write-Ok "Installed vita $tag" "-> $InstallDir"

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

        $sessionEntries = @()
        if ($env:Path) {
            $sessionEntries = $env:Path.Split(";") | Where-Object { $_ -ne "" }
        }
        if (-not ($sessionEntries -contains $InstallDir)) {
            $env:Path = "$InstallDir;$env:Path"
        }
        Write-Ok "PATH configured" "(user & current session)"
    }

    $vitaExe = Join-Path $InstallDir "vita.exe"
    if (Test-Path $vitaExe) {
        try {
            & $vitaExe shims --rebuild | Out-Null
            Write-Ok "Shims synchronized"
        } catch {
        }
    }

    Write-Host ""
    if ($Activate) {
        & $vitaExe setup --shell pwsh
    } else {
        Write-Host "  Ready! Run: " -ForegroundColor Green -NoNewline
        Write-Host "vita setup --shell pwsh" -ForegroundColor Cyan
        Write-Host ""
    }
} finally {
    Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}
