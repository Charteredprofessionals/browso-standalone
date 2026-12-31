# Builds Browso.exe, single-file animated Browso-Setup.exe, Browso-Portable.zip, and SHA256SUMS.txt into dist\.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Invoke-Cargo {
    cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args failed ($LASTEXITCODE)" }
}

function Invoke-SignFile {
    param([Parameter(Mandatory = $true)][string]$FilePath)
    if ([string]::IsNullOrWhiteSpace($env:BROWSO_SIGN_PFX) -or [string]::IsNullOrWhiteSpace($env:BROWSO_SIGN_PASS)) {
        return
    }
    if (-not (Test-Path $env:BROWSO_SIGN_PFX)) {
        throw "BROWSO_SIGN_PFX file not found: $env:BROWSO_SIGN_PFX"
    }
    $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $signtool) {
        $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if (-not $found) { throw "signtool.exe not found (install Windows SDK Signing Tools)" }
        $signtoolPath = $found.FullName
    } else {
        $signtoolPath = $signtool.Source
    }
    & $signtoolPath sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 `
        /f $env:BROWSO_SIGN_PFX /p $env:BROWSO_SIGN_PASS $FilePath
    if ($LASTEXITCODE -ne 0) { throw "signtool failed for $FilePath ($LASTEXITCODE)" }
    Write-Host "Signed: $FilePath"
}

if ($Test) {
    Invoke-Cargo test --workspace
}

New-Item -ItemType Directory -Force -Path dist | Out-Null

# 1. Build Browso.exe
Invoke-Cargo build --release -p browso
Copy-Item -Force target\release\browso.exe dist\Browso.exe
Invoke-SignFile dist\Browso.exe

# 2. Build single-file animated Browso-Setup.exe with Browso.exe + assets/ embedded
$env:BROWSO_EMBED_EXE = (Resolve-Path dist\Browso.exe).Path
$env:BROWSO_EMBED_ASSETS = (Resolve-Path assets).Path
Invoke-Cargo build --release -p browso-setup
Copy-Item -Force target\release\browso-setup.exe dist\Browso-Setup.exe
Invoke-SignFile dist\Browso-Setup.exe

# 3. Package Browso-Portable.zip (portable data/ folder next to Browso.exe)
# Browso.exe embeds blocker.zip, notes.zip, player/*, lang.txt, and extension shims via include_bytes!.
$tmp = Join-Path $env:TEMP ("browso-port-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path "$tmp\data", "$tmp\assets\filters" | Out-Null
Copy-Item -Force dist\Browso.exe "$tmp\Browso.exe"
Copy-Item -Force assets\browso.ico "$tmp\assets\browso.ico"
Copy-Item -Force assets\icon.png "$tmp\assets\icon.png"
Copy-Item -Force assets\filters\baseline.txt "$tmp\assets\filters\baseline.txt"
Copy-Item -Force assets\portable.txt "$tmp\data\README.txt"
if (Test-Path LICENSE) { Copy-Item -Force LICENSE "$tmp\LICENSE.txt" }
Remove-Item -Force -ErrorAction SilentlyContinue dist\Browso-Portable.zip
Compress-Archive -Path "$tmp\*" -DestinationPath dist\Browso-Portable.zip -Force
Remove-Item -Recurse -Force $tmp

# 4. Write SHA256SUMS.txt
$sums = Get-ChildItem dist\Browso.exe, dist\Browso-Setup.exe, dist\Browso-Portable.zip | ForEach-Object {
    $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$h  $($_.Name)  ($($_.Length) bytes)"
}
$sums | Set-Content -Encoding UTF8 dist\SHA256SUMS.txt
$sums
