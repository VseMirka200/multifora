# Измеряет обычный запуск и простой двух приложений с отдельными профилями.
param(
    [string]$Python = '.venv/Scripts/python.exe',
    [string]$QtExecutable,
    [string]$RustExecutable = 'dist/rust-migration/Multifora/Multifora.exe',
    [ValidateRange(1, 20)][int]$Samples = 3,
    [ValidateRange(1, 60)][int]$IdleSeconds = 5
)

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    if ($QtExecutable) {
        $qt = (Resolve-Path -LiteralPath $QtExecutable).Path
    } else {
        $venv = (Resolve-Path -LiteralPath $Python).Path
        $pythonPaths = @'
import sys
import sysconfig

print(sys._base_executable)
print(sysconfig.get_path("purelib"))
'@ | & $venv -
        if ($LASTEXITCODE -ne 0 -or $pythonPaths.Count -ne 2) { throw 'Could not read Python environment paths.' }
        $qt = Join-Path (Split-Path $pythonPaths[0]) 'pythonw.exe'
    }
    $rust = (Resolve-Path -LiteralPath $RustExecutable).Path
    $script = (Resolve-Path multifora_start.py).Path
    if (Get-Process Multifora,pythonw -ErrorAction SilentlyContinue) {
        throw 'Close running Multifora and pythonw processes before measuring.'
    }
    $root = (New-Item -ItemType Directory -Path ('dist/performance/' + [guid]::NewGuid())).FullName
    $report = foreach ($sample in 1..$Samples) {
        foreach ($app in 'Qt','Rust') {
            $profile = (New-Item -ItemType Directory -Path (Join-Path $root "$app-$sample")).FullName
            $settings = Join-Path $profile 'AppData/Roaming/Multifora'
            New-Item -ItemType Directory -Path $settings -Force | Out-Null
            $prefs = '{"theme_mode":"light","auto_check_updates":false,"auto_update_engines":false,"windows_context_menu":false,"window_size":[1128,804]}'
            [IO.File]::WriteAllText((Join-Path $settings 'multifora_settings.json'), $prefs)
            $start = [Diagnostics.ProcessStartInfo]::new()
            $start.UseShellExecute = $false
            $start.WorkingDirectory = (Get-Location).Path
            $start.FileName = if ($app -eq 'Qt') { $qt } else { $rust }
            if ($app -eq 'Qt' -and -not $QtExecutable) {
                $start.Arguments = '"' + $script + '"'
                $start.EnvironmentVariables['PYTHONPATH'] = $pythonPaths[1]
                $start.EnvironmentVariables['PYTHONNOUSERSITE'] = '1'
            }
            $start.EnvironmentVariables['USERPROFILE'] = $profile
            $start.EnvironmentVariables['HOME'] = $profile
            $start.EnvironmentVariables['APPDATA'] = Join-Path $profile 'AppData/Roaming'
            $start.EnvironmentVariables['LOCALAPPDATA'] = Join-Path $profile 'AppData/Local'
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $process = [Diagnostics.Process]::Start($start)
            try {
                do {
                    if ($process.HasExited) { throw "$app exited with code $($process.ExitCode)." }
                    if ($timer.ElapsedMilliseconds -gt 30000) { throw "No visible window for $app." }
                    Start-Sleep -Milliseconds 15
                    $process.Refresh()
                } until ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle.Length -ge 8)
                $startup = $timer.Elapsed.TotalMilliseconds
                Start-Sleep -Seconds 1
                $process.Refresh()
                $startCpu = $process.TotalProcessorTime.TotalMilliseconds
                $timer.Restart()
                Start-Sleep -Seconds $IdleSeconds
                $process.Refresh()
                $cpu = $process.TotalProcessorTime.TotalMilliseconds - $startCpu
                [pscustomobject]@{
                    app = $app
                    sample = $sample
                    visible_window_ms = [math]::Round($startup, 1)
                    idle_wall_ms = [math]::Round($timer.Elapsed.TotalMilliseconds, 1)
                    idle_cpu_ms = [math]::Round($cpu, 1)
                    working_set_bytes = $process.WorkingSet64
                    private_bytes = $process.PrivateMemorySize64
                    executable_bytes = (Get-Item -LiteralPath $start.FileName).Length
                }
                if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(10000) -or $process.ExitCode -ne 0) {
                    throw "Could not close $app normally."
                }
            } finally {
                if (-not $process.HasExited) { $process.Kill() }
                $process.Dispose()
            }
        }
    }
    $report | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $root 'measurements.json') -Encoding utf8
    $report | Format-Table -AutoSize
    Write-Host "Measurements: $root"
} finally {
    Pop-Location
}
