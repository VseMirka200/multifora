function Invoke-RustGuiTest {
    param(
        [Parameter(Mandatory)][string]$Executable,
        [Parameter(Mandatory)][string]$Profile,
        [string[]]$CaptureArguments
    )

    $visual = $CaptureArguments.Count -gt 0
    $mode = if ($visual) { '--migration-visual-test' } else { '--migration-smoke-test' }
    $arguments = @($mode, $Profile)
    if ($visual) { $arguments += $CaptureArguments }
    $quoted = @($arguments | ForEach-Object { '"' + $_ + '"' })
    $stderr = $Profile + '-stderr.txt'
    $process = Start-Process -FilePath $Executable -ArgumentList $quoted -PassThru -RedirectStandardError $stderr
    try {
        # Keep the native handle open so ExitCode remains available after the window closes.
        $null = $process.Handle
        if (-not $process.WaitForExit(60000)) {
            $process.Kill()
            $process.WaitForExit()
            throw "GUI timed out ($mode). Diagnostics: $stderr"
        }
        $marker = Join-Path $Profile 'window-closed.ok'
        if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $marker -PathType Leaf)) {
            $details = Get-Content -LiteralPath $stderr -Raw
            throw "GUI failed ($mode, exit $($process.ExitCode), marker $marker). $details"
        }
    } finally {
        $process.Dispose()
    }
}
