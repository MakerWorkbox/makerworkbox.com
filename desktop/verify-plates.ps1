# Verify the eight-bin queue smoke fixture and optional slicer re-exports.
param([Parameter(Mandatory)][string]$Folder, [string[]]$RoundTrip = @())
$ErrorActionPreference = 'Stop'
function Read-ArchiveText($Archive, $Name) {
    $reader = [IO.StreamReader]::new($Archive.GetEntry($Name).Open())
    try { $reader.ReadToEnd() } finally { $reader.Dispose() }
}
function Read-PlateMetadata($Element, $Name) {
    ($Element.metadata | Where-Object key -eq $Name).value
}
$source = Join-Path $Folder 'plates.3mf'
$page = Join-Path $Folder 'page.3mf'
foreach ($path in @($source, $page) + $RoundTrip) {
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $path))
    try {
        [xml]$model = Read-ArchiveText $archive '3D/3dmodel.model'
        [xml]$config = Read-ArchiveText $archive 'Metadata/model_settings.config'
        $profile = Read-ArchiveText $archive 'Metadata/project_settings.config' | ConvertFrom-Json -AsHashtable
    } finally { $archive.Dispose() }
    if (($profile.printable_area -join ',') -ne '0x0,256x0,256x256,0x256' -or [double]$profile.layer_height -ne 0.2) {
        throw "Incorrect printer settings in $path"
    }
    $plates = @($config.config.plate)
    $plateCount, $itemCount = if ($path -eq $page) { 1, 5 } else { 2, 8 }
    if ($plates.Count -ne $plateCount -or $model.model.build.item.Count -ne $itemCount) { throw "Incorrect batch size in $path" }
    $seen = @{}
    $expected = @(
        @(46.75,67.75,0), @(134.25,67.75,0), @(67.75,176.25,1), @(200.75,46.75,1), @(176.25,155.25,0),
        @(353.95,67.75,0), @(441.45,67.75,0), @(507.95,46.75,1)
    )
    for ($n = 0; $n -lt $plateCount; $n++) {
        $plate = $plates[$n]
        if ((Read-PlateMetadata $plate plater_name) -ne "Plate $($n+1)" -or $plate.model_instance.Count -ne @(5,3)[$n]) {
            throw "Incorrect plate assignments in $path"
        }
        $first = $true
        foreach ($part in $plate.model_instance) {
            $id = Read-PlateMetadata $part object_id
            $index = [int](Read-PlateMetadata $part instance_id)
            $item = @($model.model.build.item | Where-Object objectid -eq $id)[$index]
            if (!$item -or $seen["$id/$index"]) { throw "Invalid instance $id/$index" }
            $x,$y,$rotate = $expected[$seen.Count]
            $seen["$id/$index"] = $true
            $t = [double[]]($item.transform -split ' ')
            if ($first) {
                $dx = $t[9] - $x
                $dy = $t[10] - $y
                if ($path -in @($source, $page) -and ([math]::Abs($dx)+[math]::Abs($dy)) -gt 0.001) { throw 'Unexpected plate origin' }
                $first = $false
            }
            if ([math]::Abs($t[9]-$x-$dx) -gt 0.001 -or [math]::Abs($t[10]-$y-$dy) -gt 0.001 -or
                $t[1] -ne $rotate -or $t[3] -ne -$rotate -or $t[0] -ne (1-$rotate) -or $t[4] -ne (1-$rotate)) {
                throw "Incorrect relative position or rotation in $path"
            }
        }
        Write-Output "$path plate $($n+1) offset ($dx, $dy) mm"
    }
}
$parts = [IO.Compression.ZipFile]::OpenRead((Resolve-Path (Join-Path $Folder 'parts.zip')))
try {
    $list = Read-ArchiveText $parts 'Parts.txt'
    foreach ($name in '001 - 5x Bin 2x3x4U.3mf','002 - 3x Bin 2x1x4U.3mf') {
        if (!$list.Contains($name) -or !$parts.GetEntry($name)) { throw "Missing $name" }
    }
} finally { $parts.Dispose() }
