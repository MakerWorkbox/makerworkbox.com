# Run after npm run build in apps/labels/app. The desktop build consumes the checked-in archive.
param([string]$App = (Join-Path $PSScriptRoot '../apps/labels/app'))
$ErrorActionPreference = 'Stop'
$engine = Join-Path $App 'dist/engine'
$faces = Get-Content (Join-Path $engine 'fonts.json') -Raw | ConvertFrom-Json -AsHashtable
$catalog = Get-Content (Join-Path $App 'src/catalog.json') -Raw | ConvertFrom-Json
$stream = [System.IO.MemoryStream]::new()
$zip = [System.IO.Compression.ZipArchive]::new($stream, 'Create', $true)
function Add-LabelFontEntry([string]$Name,[string]$Path) {
    $entry = $zip.CreateEntry($Name, [System.IO.Compression.CompressionLevel]::Optimal)
    $entry.LastWriteTime = [DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
    $output = $entry.Open()
    try { $output.Write([System.IO.File]::ReadAllBytes($Path)) } finally { $output.Dispose() }
}
try {
    foreach ($name in $catalog.fonts) {
        $family = $name.ToLowerInvariant().Replace(' ', '-')
        if (!$faces[$family]) { throw "Missing font family $name" }
        $license = if ($family -eq 'open-sans-condensed') {'OpenSansCondensed-LICENSE.txt'} else {"node_modules/@fontsource/$family/LICENSE"}
        Add-LabelFontEntry "licenses/$family.txt" (Join-Path $App $license)
        foreach ($file in $faces[$family]) {
            if ($file -notmatch '^[a-z0-9-]+-latin-[1-9]00-(normal|italic)\.ttf$') { throw "Unexpected face $file" }
            Add-LabelFontEntry $file (Join-Path $engine $file)
        }
    }
} finally { $zip.Dispose() }
[System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'label-fonts.zip'), $stream.ToArray())
$stream.Dispose()
