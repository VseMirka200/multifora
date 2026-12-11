function Assert-SameFile($source, $target) {
  if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw "Missing file: $target" }
  if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
    throw "File differs from the original: $target"
  }
}
