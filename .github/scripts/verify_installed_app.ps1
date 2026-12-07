$version = $env:RELEASE_TAG.TrimStart('v')
$installer = (Resolve-Path "dist/installer/Multifora-Setup-$version.exe").Path
$bundle = (Resolve-Path "dist/Multifora").Path
$runId = [guid]::NewGuid().ToString("N").Substring(0, 8)
$installedPath = Join-Path $env:RUNNER_TEMP "mf-install-$runId"
$diagnostics = Join-Path $env:RUNNER_TEMP "Multifora-install-diagnostics/$runId"
$null = New-Item -ItemType Directory -Path $diagnostics -Force
$log = Join-Path $diagnostics "installer.log"
$arguments = @(
  '/VERYSILENT', '/SUPPRESSMSGBOXES', '/SP-', '/NORESTART', '/NOICONS',
  ('/DIR="{0}"' -f $installedPath), ('/LOG="{0}"' -f $log)
)
$setup = Start-Process -FilePath $installer -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
if ($setup.ExitCode -ne 0) {
  if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 80 }
  throw "Установщик завершился с кодом $($setup.ExitCode)."
}

# Загружаем только общую функцию; проверку запускаем в отдельной области видимости.
# Параметр -Installed не должен перезаписывать путь установки в вызывающем скрипте.
. (Join-Path $PSScriptRoot '../../scripts/build/assert_same_file.ps1')
& (Join-Path $PSScriptRoot '../../scripts/build/verify_application_bundle.ps1') -ApplicationPath $installedPath -Installed
foreach ($file in Get-ChildItem -LiteralPath $bundle -Recurse -File) {
  $relative = [IO.Path]::GetRelativePath($bundle, $file.FullName)
  Assert-SameFile $file.FullName (Join-Path $installedPath $relative)
}

$bundleKey = (Get-FileHash -LiteralPath "$bundle/_internal/engines/releases.json").Hash.Substring(0, 24).ToLowerInvariant()
$engineBundle = (Resolve-Path "dist/installer-engines/$bundleKey").Path
foreach ($file in Get-ChildItem -LiteralPath $engineBundle -Recurse -File) {
  $relative = [IO.Path]::GetRelativePath($engineBundle, $file.FullName)
  Assert-SameFile $file.FullName (Join-Path "$installedPath/_internal/engines/bundled" $relative)
}

# Изолированный профиль проверяет работу движков из установщика без пользовательского кеша.
$profileRoot = Join-Path $env:RUNNER_TEMP "mf-$runId"
$previousEnvironment = @{}
$smokeEnvironment = @{
  USERPROFILE = $profileRoot
  LOCALAPPDATA = (Join-Path $profileRoot "local")
  APPDATA = (Join-Path $profileRoot "AppData/Roaming")
  QT_QPA_PLATFORM = "windows"
}
try {
  foreach ($key in $smokeEnvironment.Keys) {
    $previousEnvironment[$key] = [Environment]::GetEnvironmentVariable($key, "Process")
    [Environment]::SetEnvironmentVariable($key, $smokeEnvironment[$key], "Process")
  }
  $app = Start-Process -FilePath (Join-Path $installedPath "Multifora.exe") `
    -ArgumentList @("--release-smoke-test", ('"{0}"' -f $diagnostics)) `
    -WorkingDirectory $installedPath -PassThru -WindowStyle Hidden
  if (-not $app.WaitForExit(480000)) {
    taskkill.exe /PID $app.Id /T /F
    throw "Установленное приложение не завершило проверку за 8 минут."
  }
  $report = Join-Path $diagnostics "smoke.log"
  if ($app.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $report -PathType Leaf)) {
    throw "Проверка установленного приложения завершилась с кодом $($app.ExitCode)."
  }
} finally {
  foreach ($key in $previousEnvironment.Keys) {
    [Environment]::SetEnvironmentVariable($key, $previousEnvironment[$key], "Process")
  }
  $runtimeLog = Join-Path $profileRoot "AppData/Roaming/Multifora/logs/multifora_logs.txt"
  if (Test-Path -LiteralPath $runtimeLog) {
    Copy-Item -LiteralPath $runtimeLog -Destination (Join-Path $diagnostics "application.log")
  }
  $report = Join-Path $diagnostics "smoke.log"
  if (Test-Path -LiteralPath $report) { Get-Content -LiteralPath $report }
}
