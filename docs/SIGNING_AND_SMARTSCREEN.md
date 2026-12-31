# Windows SmartScreen & Code Signing Runbook

This runbook covers how to reduce Windows SmartScreen warnings and sign **`Browso.exe`** and **`Browso-Setup.exe`** using repository secrets (never committing certificates or passwords to git).

## 1. Why SmartScreen Flags Unsigned Rust Executables

Windows Defender SmartScreen uses a **reputation model**, not just malware signatures:

- Every newly compiled `Browso.exe` and `Browso-Setup.exe` has a new SHA-256 hash and **zero download reputation**.
- Without an Authenticode signature from a trusted Certificate Authority (CA), SmartScreen displays *"Windows protected your PC"* until enough users download and run that exact hash.
- Rust release binaries (`opt-level = "s"`, `strip = true`, `lto = "thin"`) and self-extracting installers (`Browso-Setup.exe` embeds `Browso.exe` and `assets/`) also occasionally trigger heuristic false positives in Microsoft Defender until reviewed.

---

## 2. Immediate Free Step: Submit Releases to Microsoft Security Intelligence

After each GitHub Release, submit **`dist/Browso-Setup.exe`** (and **`dist/Browso.exe`**) for clean/false-positive review — free, no certificate required:

1. Open [Microsoft Security Intelligence — File Submission](https://www.microsoft.com/en-us/wdsi/filesubmission).
2. Sign in with a Microsoft account and select **Software developer**.
3. Upload `Browso-Setup.exe` (and `Browso.exe` in a separate submission if flagged).
4. Choose **Microsoft Defender Antivirus** and mark the assessment as:
   - *"Incorrectly detected as malware/malicious"* (if blocked by Defender), or
   - *"Submit a file for review"* / clean software submission.
5. Include the GitHub release URL (`https://github.com/Charteredprofessionals/browso-standalone/releases`), license (`MIT`), and a brief note that Browso is an open-source Rust browser installer.
6. Re-submit after new version tags while unsigned.

---

## 3. Free / Low-Cost Open-Source Code Signing Options

### Option A: SignPath Foundation (Recommended — Free for OSS, CI-native)
- **Cost:** Free for qualified open-source projects (MIT license qualifies).
- **Pros:** Cloud HSM (no USB hardware token), native GitHub Actions integration, builds reputation across releases on the same signer identity.
- **How to apply:** [https://signpath.org/](https://signpath.org/) — provide your public GitHub repository, MIT license, release workflow (`.github/workflows/ci.yml`), and maintainer details.

### Option B: Certum Open Source Code Signing
- **Cost:** Low-cost OSS option (typically requires identity verification and SimplySign cloud token or USB token).
- **Pros:** Works locally on Windows and with Windows `signtool.exe`.
- **Note:** Standard (OV) certificates build SmartScreen reputation gradually per certificate; EV certificates historically accelerated reputation, though Microsoft's reputation rules still favor consistent signing history and volume.
- **How to apply:** Search *"Certum Open Source Code Signing"* on [certum.eu](https://www.certum.eu/).

### Option C: Azure Artifact Signing (formerly Trusted Signing)
- **Cost:** Low monthly subscription (eligible regions/orgs only).
- **Pros:** Cloud-only HSM, short-lived certificates, fast GitHub Actions integration via OIDC, zero `.pfx` files to manage.

---

## 4. Signing Configuration (`build.ps1` & GitHub Actions)

Store signing credentials **only** in GitHub Actions Repository Secrets (or local environment variables during manual release builds):

| Secret / Env Var | Value |
| --- | --- |
| `BROWSO_SIGN_PFX` | Base64-encoded contents of your `.pfx` code-signing certificate |
| `BROWSO_SIGN_PASS` | Password protecting the `.pfx` file |

> **Never commit `.pfx`, `.cer`, `.key`, or passwords to the repository.**

### Signing Order (Critical)
1. Build `dist\Browso.exe`
2. **Sign `dist\Browso.exe`** (before embedding it!)
3. Build `dist\Browso-Setup.exe` (embeds the signed `Browso.exe`)
4. **Sign `dist\Browso-Setup.exe`**
5. Package `dist\Browso-Portable.zip` (contains the signed `Browso.exe`)
6. Generate `dist\SHA256SUMS.txt` **last**, after signing

### Helper Function for `build.ps1`

```powershell
function Invoke-SignFile {
    param([Parameter(Mandatory)][string]$FilePath)
    if (-not $env:BROWSO_SIGN_PFX -or -not $env:BROWSO_SIGN_PASS) {
        Write-Host "Skipping Authenticode signing for $FilePath (BROWSO_SIGN_PFX/BROWSO_SIGN_PASS not set)."
        return
    }

    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending |
        Select-Object -First 1 -ExpandProperty FullName
    if (-not $signtool) { throw "signtool.exe not found. Install the Windows 10/11 SDK." }

    $pfxPath = Join-Path $env:TEMP ("browso-sign-" + [guid]::NewGuid().ToString("N") + ".pfx")
    try {
        [IO.File]::WriteAllBytes($pfxPath, [Convert]::FromBase64String($env:BROWSO_SIGN_PFX))
        & $signtool sign /f $pfxPath /p $env:BROWSO_SIGN_PASS `
            /fd SHA256 /td SHA256 `
            /tr http://timestamp.digicert.com `
            /d "Browso" $FilePath
        if ($LASTEXITCODE -ne 0) { throw "signtool failed for $FilePath ($LASTEXITCODE)" }
    } finally {
        Remove-Item -Force -ErrorAction SilentlyContinue $pfxPath
    }
}
```

Call `Invoke-SignFile dist\Browso.exe` right after copying `dist\Browso.exe`, and `Invoke-SignFile dist\Browso-Setup.exe` right after copying `dist\Browso-Setup.exe`.

### GitHub Actions Step (`.github/workflows/ci.yml`)

Pass the secrets only to the build/package step inside `windows-build-and-test` (do not run on untrusted fork PRs):

```yaml
      - name: Build, test, sign, and package release artifacts
        shell: pwsh
        env:
          BROWSO_SIGN_PFX: ${{ github.event_name != 'pull_request' && secrets.BROWSO_SIGN_PFX || '' }}
          BROWSO_SIGN_PASS: ${{ github.event_name != 'pull_request' && secrets.BROWSO_SIGN_PASS || '' }}
        run: .\build.ps1 -Test
```

Verify the signature locally or in CI:

```powershell
Get-AuthenticodeSignature dist\Browso.exe, dist\Browso-Setup.exe |
    Format-Table Path, Status, @{N='Signer';E={$_.SignerCertificate.Subject}} -AutoSize
```

---

## 5. User SHA-256 Verification (Matches `dist/SHA256SUMS.txt`)

`build.ps1` emits `dist/SHA256SUMS.txt` in this exact format:

```text
<lowercase-sha256>  Browso.exe  (<size> bytes)
<lowercase-sha256>  Browso-Setup.exe  (<size> bytes)
<lowercase-sha256>  Browso-Portable.zip  (<size> bytes)
```

### Quick Single-File Check (PowerShell)

```powershell
Get-FileHash .\Browso-Setup.exe -Algorithm SHA256
```

Compare the printed `Hash` (case-insensitive) against the line for `Browso-Setup.exe` in `SHA256SUMS.txt`.

### Automated Check Against `SHA256SUMS.txt` (PowerShell)

Run in the folder containing `SHA256SUMS.txt` and your downloaded file(s):

```powershell
Get-Content .\SHA256SUMS.txt | Where-Object { $_.Trim() -ne "" } | ForEach-Object {
    $parts = $_ -split "\s+"
    $expected = $parts[0].ToLowerInvariant()
    $name = $parts[1]
    if (Test-Path $name) {
        $actual = (Get-FileHash $name -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -eq $expected) {
            Write-Host "OK       $name" -ForegroundColor Green
        } else {
            Write-Host "MISMATCH $name (expected $expected, got $actual)" -ForegroundColor Red
        }
    }
}
```
