param([string]$Output = 'tree-metrics.json')
$ErrorActionPreference = 'Stop'
$files = @(git ls-files)
if ($LASTEXITCODE -ne 0) { throw 'git ls-files failed' }
$bytes = [long]0
$rustLines = [long]0
$pythonLines = [long]0
foreach ($path in $files) {
    $bytes += (Get-Item -LiteralPath $path).Length
    if ($path.EndsWith('.rs')) { $rustLines += [IO.File]::ReadAllLines((Resolve-Path -LiteralPath $path).Path).Length }
    if ($path.EndsWith('.py')) { $pythonLines += [IO.File]::ReadAllLines((Resolve-Path -LiteralPath $path).Path).Length }
}
$metadata = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$m = $metadata | ConvertFrom-Json
$members = @($m.workspace_members)
$nodes = @{}
foreach ($node in $m.resolve.nodes) { $nodes[$node.id] = $node }
$direct = [Collections.Generic.HashSet[string]]::new()
$all = [Collections.Generic.HashSet[string]]::new()
$pending = [Collections.Generic.Queue[string]]::new()
foreach ($member in $members) {
    foreach ($dep in $nodes[$member].dependencies) {
        if ($dep -notin $members) { [void]$direct.Add($dep); $pending.Enqueue($dep) }
    }
}
while ($pending.Count) {
    $id = $pending.Dequeue()
    if ($id -in $members -or -not $all.Add($id)) { continue }
    foreach ($dep in $nodes[$id].dependencies) { $pending.Enqueue($dep) }
}
$bundle = 'dist/rust-migration'
$packages = @()
if (Test-Path -LiteralPath $bundle) {
    $packages = @(Get-ChildItem -LiteralPath $bundle -Recurse -File | Where-Object { $_.Extension -in '.exe','.zip' } | ForEach-Object {
        @{ file = $_.Name; bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
    })
}
@{
    commit = (git rev-parse HEAD)
    tracked_files = $files.Count
    tracked_bytes = $bytes
    rust_physical_lines = $rustLines
    python_physical_lines = $pythonLines
    external_direct_dependencies = $direct.Count
    external_transitive_only_dependencies = $all.Count - $direct.Count
    external_total_dependencies = $all.Count
    target = 'x86_64-pc-windows-msvc'
    package_files = $packages
} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $Output -Encoding utf8
Get-Content -LiteralPath $Output
