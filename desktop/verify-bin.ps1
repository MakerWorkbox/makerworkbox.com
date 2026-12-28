# Check the files produced by --smoke without loading the Rust engine.
param([Parameter(Mandatory)][string]$Folder, [switch]$Queue, [switch]$HF, [switch]$Pockets, [switch]$WallSlots)
$ErrorActionPreference = 'Stop'
$project = Get-Content -Raw -LiteralPath (Join-Path $Folder 'bin.mwb') | ConvertFrom-Json
if ($WallSlots) {
    $bin = $project.bin
    if ($project.version -ne 18 -or $bin.finish.side -ne 'Left' -or $bin.finish.label -ne 'Snap' -or
        $bin.rows -ne 3 -or [bool]$bin.hf -ne $HF.IsPresent -or
        ($HF -and $bin.hf.distribution -ne 'Columns') -or (!$HF -and !$bin.finish.per_slot)) {
        throw 'Expected three snap slots on the left wall.'
    }
} elseif ($Pockets) {
    if ($project.version -ne 17 -or $project.bin.tools.pockets.Count -ne 3 -or [bool]$project.bin.hf -ne $HF.IsPresent) {
        throw 'Expected three tool pockets in a version 17 bin.'
    }
} elseif ($Queue) {
    if ($project.version -ne 3 -or $project.jobs.Count -ne 2 -or $project.jobs[0].copies -ne 5 -or $project.jobs[1].copies -ne 3) {
        throw 'Expected the eight-bin queue fixture.'
    }
} elseif ($HF) {
    if ($project.version -ne 5 -or $project.bin.hf.case -ne 'Medium' -or $project.bin.hf.distribution -ne 'Columns' -or $project.bin.finish.label -ne 'Snap') {
        throw 'Expected the HF medium bin with snap labels.'
    }
} elseif ($project.version -ne 1 -or $project.bin.width -ne 2 -or $project.bin.depth -ne 3 -or $project.bin.height -ne 4) {
    throw 'Expected the default 2 × 3 × 4 U fixture.'
}
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath (Join-Path $Folder 'bin.3mf')))
try {
    foreach ($name in '[Content_Types].xml', '_rels/.rels', '3D/3dmodel.model') {
        if (!$zip.GetEntry($name)) { throw "Missing $name" }
    }
    $reader = [IO.StreamReader]::new($zip.GetEntry('3D/3dmodel.model').Open())
    try { [xml]$xml = $reader.ReadToEnd() } finally { $reader.Dispose() }
} finally { $zip.Dispose() }
$model = $xml.model
if ($model.unit -ne 'millimeter' -or @($model.build.item).Count -ne 1 -or
    $model.build.item.objectid -ne $model.resources.object.id -or $model.build.item.transform) {
    throw 'Expected one untransformed object in millimeters.'
}
$mesh = $model.resources.object.mesh
$vertices = $mesh.vertices.vertex
$triangles = $mesh.triangles.triangle
$extents = foreach ($axis in 'x','y','z') {
    $values = $vertices | ForEach-Object { [double]$_.$axis } | Measure-Object -Minimum -Maximum
    $values.Maximum - $values.Minimum
}
# Baseline from the generator WASM engine for this fixture.
$expected = 83.5, 125.5, 31.74
$faces = 6800
if ($Queue) {
    # First plate from dashboard pack.js with three standard bins and two snap-label bins.
    $expected = 216.5, 213, 31.74
    $faces = 3 * 6800 + 2 * 4928
} elseif ($HF) {
    $expected = 80.45, 110.25, 49.25
    $faces = 1434
}
if ($Pockets) {
    if ($HF) {
        $faces = 2678
    } else {
        $expected = 62.5, 83.5, 31.74
        $faces = 9634
    }
}
if ($WallSlots) {
    $faces = 13312
    if ($HF) {
        $expected = 80.45, 165.75, 49.25
        $faces = 2556
    }
}
foreach ($i in 0..2) {
    if ([Math]::Abs($extents[$i] - $expected[$i]) -gt 0.01) { throw "Incorrect size on axis $i" }
}
if ($triangles.Count -ne $faces) { throw 'Unexpected triangle count.' }
$edges = @{}
foreach ($face in $triangles) {
    $indices = [int]$face.v1, [int]$face.v2, [int]$face.v3
    foreach ($i in 0..2) {
        $a = $indices[$i]
        $b = $indices[($i+1)%3]
        if ($a -lt 0 -or $a -ge $vertices.Count -or $a -eq $b) { throw 'Invalid triangle index.' }
        if ($edges.ContainsKey("$a $b")) { throw 'Repeated oriented edge.' }
        $edges["$a $b"] = "$b $a"
    }
}
foreach ($reverse in $edges.Values) {
    if (!$edges.ContainsKey($reverse)) { throw 'Open edge.' }
}
Write-Output "$($extents -join ' × ') mm, $($triangles.Count) triangles, closed mesh."
if (@($model.resources.basematerials.base).Count -gt 1) { throw 'Expected a single material.' }
