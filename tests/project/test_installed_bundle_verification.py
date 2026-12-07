"""Регрессия: проверка установленной сборки не подменяет путь флагом Installed."""

import hashlib
import shutil
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


@pytest.mark.skipif(shutil.which("pwsh") is None, reason="Требуется PowerShell 7")
def test_installed_bundle_verification_preserves_installation_path(tmp_path):
    for name in (
        ".github/scripts/verify_installed_app.ps1",
        "scripts/build/verify_application_bundle.ps1",
        "scripts/build/assert_same_file.ps1",
    ):
        destination = tmp_path / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, destination)

    def write(name: str, data: bytes = b"fixture") -> None:
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    for name in (
        "assets/icon.ico",
        "assets/ui/test.svg",
        "engines/releases.json",
        "licenses/Multifora-and-ArtCraft.txt",
        "licenses/craft/test.txt",
    ):
        write(name)
        write(f"dist/Multifora/_internal/{name}")
    write("LICENSE")
    write("dist/Multifora/_internal/licenses/LICENSE")
    write("dist/Multifora/Multifora.exe")
    write("dist/installer/Multifora-Setup-2.0.0.exe")
    engine_key = hashlib.sha256(b"fixture").hexdigest()[:24]
    write(f"dist/installer-engines/{engine_key}/test-engine.exe")
    (tmp_path / "runner").mkdir()

    # Подменяем только запуск процессов Windows; проверки файлов и хешей настоящие.
    wrapper = r"""
$ErrorActionPreference = 'Stop'
$env:RELEASE_TAG = 'v2.0.0'
$env:RUNNER_TEMP = (Resolve-Path 'runner').Path
function Start-Process {
  param($FilePath, $ArgumentList, $WorkingDirectory, [switch]$Wait,
        [switch]$PassThru, $WindowStyle)
  if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) {
    throw "Invalid executable path: $FilePath"
  }
  if ($Wait) {
    $dirArgument = @($ArgumentList | Where-Object { $_ -like '/DIR=*' })[0]
    $destination = $dirArgument.Substring(5).Trim('"')
    $null = New-Item -ItemType Directory -Path $destination -Force
    Copy-Item -Path 'dist/Multifora/*' -Destination $destination -Recurse
    $bundled = Join-Path $destination '_internal/engines/bundled'
    $null = New-Item -ItemType Directory -Path $bundled -Force
    $engine = Get-ChildItem 'dist/installer-engines' -Directory | Select-Object -First 1
    Copy-Item -LiteralPath (Join-Path $engine.FullName 'test-engine.exe') -Destination $bundled
    return [pscustomobject]@{ ExitCode = 0 }
  }
  if ($FilePath -ne (Join-Path $WorkingDirectory 'Multifora.exe')) {
    throw "Invalid working directory: $WorkingDirectory"
  }
  $report = Join-Path ($ArgumentList[1].Trim('"')) 'smoke.log'
  Set-Content -LiteralPath $report -Value 'Smoke OK'
  $process = [pscustomobject]@{ ExitCode = 0 }
  $process | Add-Member -MemberType ScriptMethod -Name WaitForExit -Value { param($timeout) return $true }
  return $process
}
& './.github/scripts/verify_installed_app.ps1'
"""
    wrapper_path = tmp_path / "test_installation.ps1"
    wrapper_path.write_text(wrapper, encoding="utf-8")
    result = subprocess.run(
        ["pwsh", "-NoProfile", "-NonInteractive", "-File", str(wrapper_path)],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=30,
        check=False,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    assert "Smoke OK" in result.stdout
