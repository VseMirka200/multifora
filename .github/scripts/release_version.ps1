param([string]$Stamp)

$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).ProviderPath
$manifestPath = Join-Path $repository 'Cargo.toml'
$lockPath = Join-Path $repository 'Cargo.lock'
$manifest = [IO.File]::ReadAllText($manifestPath)
$versionPattern = '(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
$manifestPattern = '(?m)^version = "(?<version>' + $versionPattern + ')"(?=\r?$)'
$versions = [regex]::Matches($manifest, $manifestPattern)
if ($versions.Count -ne 1) { throw 'Cargo.toml must contain one package version in X.Y.Z format.' }
$base = [version]$versions[0].Groups['version'].Value
$tagPattern = '^v' + $versionPattern + '$'

if ($Stamp) {
    if ($Stamp -cnotmatch $tagPattern) { throw 'A release tag must have the vX.Y.Z format.' }
    $number = $Stamp.Substring(1)
    $lock = [IO.File]::ReadAllText($lockPath)
    $lockPattern = '(?m)(?<package>^\[\[package\]\]\r?\nname = "multifora"\r?\n)version = "' + [regex]::Escape($base.ToString()) + '"(?=\r?$)'
    if ([regex]::Matches($lock, $lockPattern).Count -ne 1) {
        throw 'Cargo.lock must contain the current Multifora package version.'
    }
    $stampedManifest = [regex]::Replace($manifest, $manifestPattern, ('version = "' + $number + '"'))
    $stampedLock = [regex]::Replace($lock, $lockPattern, ('${package}version = "' + $number + '"'))
    [IO.File]::WriteAllText($manifestPath, $stampedManifest)
    [IO.File]::WriteAllText($lockPath, $stampedLock)
    return
}

$tags = @(git -C $repository tag --list 'v*')
if ($LASTEXITCODE -ne 0) { throw 'Could not list release tags.' }
$current = @(git -C $repository tag --points-at HEAD)
if ($LASTEXITCODE -ne 0) { throw 'Could not list tags for HEAD.' }
$exact = $current | Where-Object { $_ -cmatch $tagPattern } |
    ForEach-Object { [version]$_.Substring(1) } | Sort-Object -Descending | Select-Object -First 1
if ($exact -and $exact -ge $base) {
    "v$exact"
    return
}
$latest = $tags | Where-Object { $_ -cmatch $tagPattern } |
    ForEach-Object { [version]$_.Substring(1) } | Sort-Object -Descending | Select-Object -First 1
if ($latest -and $latest -ge $base) {
    $base = New-Object version($latest.Major, $latest.Minor, ($latest.Build + 1))
}
"v$base"
