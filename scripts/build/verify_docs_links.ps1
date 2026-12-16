param([string]$Site = 'site')

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Site).Path
$pages = @(Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.html')
if (!$pages.Count) { throw "В каталоге $root нет HTML-страниц." }

# mdBook записывает путь публикации в base на странице 404.
$notFound = Get-Content -LiteralPath (Join-Path $root '404.html') -Raw -Encoding UTF8
$baseTag = [regex]::Match($notFound, '<base href="([^"]+)"')
if (!$baseTag.Success) { throw 'На странице 404 отсутствует путь публикации mdBook.' }
$siteUrl = [uri]::new([uri]'https://docs.invalid/', $baseTag.Groups[1].Value)

$documents = @{}
$errors = [Collections.Generic.List[string]]::new()
$checked = 0
foreach ($page in $pages) {
    $relative = $page.FullName.Substring($root.Length + 1).Replace('\', '/')
    $pageUrl = [uri]::new($siteUrl, $relative)
    if ($relative -eq '404.html') { $pageUrl = $siteUrl }
    $html = Get-Content -LiteralPath $page.FullName -Raw -Encoding UTF8
    $links = [regex]::Matches($html, '\b(?:href|src)="([^"]+)"|content="\d+;\s*url=([^"]+)"')
    foreach ($link in $links) {
        $value = [Net.WebUtility]::HtmlDecode($link.Groups[1].Value + $link.Groups[2].Value)
        $url = [uri]::new($pageUrl, $value)
        if ($url.Host -ne $siteUrl.Host) { continue }
        $checked++

        if (!$url.AbsolutePath.StartsWith($siteUrl.AbsolutePath, [StringComparison]::Ordinal)) {
            $errors.Add("$relative -> $value")
            continue
        }
        $path = [uri]::UnescapeDataString($url.AbsolutePath.Substring($siteUrl.AbsolutePath.Length))
        $target = Join-Path $root $path
        if (Test-Path -LiteralPath $target -PathType Container) {
            $target = Join-Path $target 'index.html'
        }
        if (!(Test-Path -LiteralPath $target -PathType Leaf)) {
            $errors.Add("$relative -> $value")
            continue
        }
        if ($url.Fragment.Length -gt 1 -and $target.EndsWith('.html')) {
            if (!$documents.ContainsKey($target)) {
                $documents[$target] = Get-Content -LiteralPath $target -Raw -Encoding UTF8
            }
            $anchor = [uri]::UnescapeDataString($url.Fragment.Substring(1))
            if (!$documents[$target].Contains('id="' + $anchor + '"')) {
                $errors.Add("$relative -> $value")
            }
        }
    }
}

if ($errors.Count) {
    throw ("Недействительные ссылки в собранном сайте:`n" + ($errors -join "`n"))
}
Write-Host "Проверено внутренних ссылок и ресурсов: $checked."
