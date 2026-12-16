param(
    [Parameter(Mandatory)][string]$BeforeExecutable,
    [Parameter(Mandatory)][string]$AfterExecutable,
    [int]$Samples = 5,
    [int]$IdleSeconds = 5,
    [string]$RendererDirectory,
    [string]$Output = 'performance.json'
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows PowerShell 7 required.' }
if ($Samples -lt 1 -or $IdleSeconds -lt 1) { throw 'Positive sample count and idle interval required.' }
if (Get-Process Multifora -ErrorAction SilentlyContinue) { throw 'Close existing Multifora before measuring.' }
$before = (Resolve-Path -LiteralPath $BeforeExecutable).Path
$after = (Resolve-Path -LiteralPath $AfterExecutable).Path
if ($before -eq $after) { throw 'Distinct executables required.' }
$root = Join-Path ([IO.Path]::GetTempPath()) ("multifora-perf-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$rendererFiles = @()
$results = [Collections.Generic.List[object]]::new()
try {
    if ($RendererDirectory) {
        foreach ($exe in @($before, $after)) {
            foreach ($name in 'opengl32.dll','libgallium_wgl.dll','libglapi.dll') {
                $source = Join-Path $RendererDirectory $name
                if ($name -eq 'libglapi.dll' -and -not (Test-Path -LiteralPath $source)) { continue }
                $target = Join-Path (Split-Path -Parent $exe) $name
                if (Test-Path -LiteralPath $target) { throw "Refusing to overwrite $target" }
                Copy-Item -LiteralPath $source -Destination $target
                $rendererFiles += $target
            }
        }
    }
    for ($sample = 1; $sample -le $Samples; $sample++) {
        # Чередуем порядок запуска, чтобы уменьшить систематическое влияние кеша.
        $order = if ($sample % 2) { @('before','after') } else { @('after','before') }
        foreach ($label in $order) {
            $exe = if ($label -eq 'before') { $before } else { $after }
            $profile = Join-Path $root "$sample-$label"
            $roaming = Join-Path $profile 'AppData/Roaming'
            $local = Join-Path $profile 'AppData/Local'
            $settings = Join-Path $roaming 'Multifora'
            New-Item -ItemType Directory -Path $settings,$local -Force | Out-Null
            @{
                auto_check_updates = $false
                auto_update_engines = $false
                windows_context_menu = $false
                desktop_shortcut = $false
                start_menu_shortcut = $false
                theme_mode = 'light'
                window_size = @(1128,804)
                window_maximized = $false
            } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $settings 'multifora_settings.json') -Encoding utf8
            $info = [Diagnostics.ProcessStartInfo]::new($exe)
            $info.UseShellExecute = $false
            $info.WorkingDirectory = Split-Path -Parent $exe
            $info.Environment['USERPROFILE'] = $profile
            $info.Environment['HOME'] = $profile
            $info.Environment['APPDATA'] = $roaming
            $info.Environment['LOCALAPPDATA'] = $local
            if ($RendererDirectory) { $info.Environment['GALLIUM_DRIVER'] = 'llvmpipe' }
            $proc = $null
            try {
                $clock = [Diagnostics.Stopwatch]::StartNew()
                $proc = [Diagnostics.Process]::Start($info)
                do {
                    if ($proc.HasExited) { throw "$label exited before showing its window: $($proc.ExitCode)" }
                    if ($clock.ElapsedMilliseconds -gt 60000) { throw "$label startup timed out" }
                    $proc.Refresh()
                    if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and $proc.MainWindowTitle -eq 'Мультифора') { break }
                    Start-Sleep -Milliseconds 10
                } while ($true)
                $startup = $clock.Elapsed.TotalMilliseconds
                Start-Sleep -Seconds 3
                $proc.Refresh()
                $cpu = $proc.TotalProcessorTime.TotalMilliseconds
                $idle = [Diagnostics.Stopwatch]::StartNew()
                Start-Sleep -Seconds $IdleSeconds
                $proc.Refresh()
                $cpuDelta = $proc.TotalProcessorTime.TotalMilliseconds - $cpu
                $results.Add([pscustomobject]@{
                    build = $label; sample = $sample
                    window_ms = [math]::Round($startup,2)
                    working_set_bytes = $proc.WorkingSet64
                    private_bytes = $proc.PrivateMemorySize64
                    idle_cpu_ms = [math]::Round($cpuDelta,2)
                    idle_elapsed_ms = [math]::Round($idle.Elapsed.TotalMilliseconds,2)
                    idle_cpu_percent_one_core = [math]::Round(100 * $cpuDelta / $idle.Elapsed.TotalMilliseconds,2)
                    idle_cpu_percent_total = [math]::Round(100 * $cpuDelta / ($idle.Elapsed.TotalMilliseconds * [Environment]::ProcessorCount),2)
                    threads = $proc.Threads.Count
                    handles = $proc.HandleCount
                    exe_bytes = (Get-Item -LiteralPath $exe).Length
                    exe_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
                })
                if (-not $proc.CloseMainWindow() -or -not $proc.WaitForExit(10000)) { throw "$label did not close normally" }
            } finally {
                if ($proc) {
                    if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
                    $proc.Dispose()
                }
            }
        }
    }
    $report = @{
        os = [Environment]::OSVersion.VersionString
        logical_processors = [Environment]::ProcessorCount
        renderer = $(if ($RendererDirectory) { 'Mesa llvmpipe (software)' } else { 'system' })
        startup_definition = 'Process.Start to main window handle with expected title, polled at 10 ms'
        samples = $results
    }
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $Output -Encoding utf8
    Get-Content -LiteralPath $Output
} finally {
    foreach ($file in $rendererFiles) { Remove-Item -LiteralPath $file }
    Remove-Item -LiteralPath $root -Recurse -Force
}
