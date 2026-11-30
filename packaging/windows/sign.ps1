# Sign Windows build artifacts with the project's Authenticode certificate.
#
# Usage (from the repository root):
#   powershell -File packaging/windows/sign.ps1 target\release\filedrop.exe
#
# Requires WINDOWS_SIGNING_PFX_BASE64 and WINDOWS_SIGNING_PFX_PASSWORD in the
# environment. The certificate is a self-signed project certificate: it proves
# the file came from this project's release pipeline, but Windows SmartScreen
# still shows "Unknown publisher" until the certificate (or a paid one) is
# trusted by the machine.

param(
    [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
    [string[]]$Files
)

$ErrorActionPreference = "Stop"

if (-not $env:WINDOWS_SIGNING_PFX_BASE64) {
    Write-Host "::warning::WINDOWS_SIGNING_PFX_BASE64 is not set; artifacts are unsigned"
    exit 0
}

$pfx = Join-Path $env:RUNNER_TEMP "filedrop-signing.pfx"
[IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_SIGNING_PFX_BASE64))

$signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $signtool) {
    $signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x86\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
}
if (-not $signtool) { throw "signtool.exe not found on this runner" }

foreach ($file in $Files) {
    if (-not (Test-Path $file)) { throw "cannot sign missing file: $file" }
    & $signtool.FullName sign /fd SHA256 /f $pfx /p $env:WINDOWS_SIGNING_PFX_PASSWORD $file
    if ($LASTEXITCODE -ne 0) { throw "signtool failed for $file (exit $LASTEXITCODE)" }

    $signature = Get-AuthenticodeSignature $file
    if (-not $signature.SignerCertificate) { throw "$file has no Authenticode signature" }
    if ($signature.SignerCertificate.Subject -notmatch "CN=FileDrop contributors") {
        throw "$file was signed by an unexpected certificate: $($signature.SignerCertificate.Subject)"
    }
    Write-Host "signed $file by $($signature.SignerCertificate.Subject) (status: $($signature.Status))"
}
