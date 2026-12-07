# Проверка наличия файла и совпадения контрольной суммы.
function Assert-SameFile($source, $target) {
  if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw "Не найден файл $target" }
  if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
    throw "Файл $target отличается от исходного."
  }
}
