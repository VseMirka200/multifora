param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9a-fA-F]{40}$')]
    [string]$SigningThumbprint,
    [string]$InnoCompiler,
    [string]$SignTool
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Run with PowerShell 7 on Windows.' }

$certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$SigningThumbprint"
if (-not $certificate.HasPrivateKey) { throw 'The signing certificate has no private key.' }
$now = Get-Date
if ($now -lt $certificate.NotBefore -or $now -gt $certificate.NotAfter) {
    throw 'The signing certificate is outside its validity period.'
}

$previousPublisher = $env:MULTIFORA_PUBLISHER_SHA256
Push-Location $PSScriptRoot
try {
    $env:MULTIFORA_PUBLISHER_SHA256 = $certificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256)
    & "$PSScriptRoot/build_rust_app.ps1" -Channel preview
    & "$PSScriptRoot/package_rust_preview.ps1" -Channel preview -SigningThumbprint $SigningThumbprint `
        -InnoCompiler $InnoCompiler -SignTool $SignTool
} finally {
    $env:MULTIFORA_PUBLISHER_SHA256 = $previousPublisher
    Pop-Location
}
