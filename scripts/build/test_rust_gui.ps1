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
    $rendererFiles = @()
    $process = $null
    $oldDriver = $env:GALLIUM_DRIVER
    try {
        if ($env:MULTIFORA_TEST_OPENGL_DIR) {
            # Mesa is only present beside the executable for the smoke/capture run.
            foreach ($name in 'opengl32.dll','libgallium_wgl.dll','libglapi.dll') {
                $source = Join-Path $env:MULTIFORA_TEST_OPENGL_DIR $name
                if ($name -eq 'libglapi.dll' -and -not (Test-Path -LiteralPath $source)) { continue }
                $target = Join-Path (Split-Path -Parent $Executable) $name
                if (Test-Path -LiteralPath $target) { throw "Renderer file already exists: $target" }
                Copy-Item -LiteralPath $source -Destination $target -ErrorAction Stop
                $rendererFiles += $target
            }
            $env:GALLIUM_DRIVER = 'llvmpipe'
        }
        $process = Start-Process -FilePath $Executable -ArgumentList $quoted -PassThru -RedirectStandardError $stderr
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
        if ($process) { $process.Dispose() }
        foreach ($file in $rendererFiles) { Remove-Item -LiteralPath $file }
        $env:GALLIUM_DRIVER = $oldDriver
    }
}
