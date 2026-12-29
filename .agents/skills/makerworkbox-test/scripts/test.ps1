#Requires -Version 7.2
[CmdletBinding()]
param(
    [string]$Root = '.',
    [ValidateSet('Desktop','Shared','All')][string]$Suite = 'Desktop',
    [string]$Filter,
    [switch]$Offline,
    [string]$ScadRoot,
    [ValidateRange(10,1500)][int]$TimeoutSeconds = 900
)
$ErrorActionPreference = 'Stop'
$rootPath = (Resolve-Path -LiteralPath $Root).Path
$desktop = Join-Path $rootPath 'desktop'
$shared = if ($ScadRoot) { (Resolve-Path -LiteralPath $ScadRoot).Path } else { Join-Path $rootPath 'apps/cad/source' }
if (!(Test-Path "$desktop/src/labels.rs") -or !(Test-Path "$shared/crates/workbox-scad-ui/Cargo.toml")) {
    throw 'Pass the desktop suite root and check that the shared crates are available.'
}
if ($Filter -and ($Filter.StartsWith('-') -or $Suite -eq 'All')) { throw 'Use one suite and a test name or module prefix.' }
if ($Suite -ne 'Shared' -or !$ScadRoot) {
    $check = Join-Path $PSScriptRoot '../../makerworkbox-develop/scripts/checkout.py'
    python $check $rootPath
    if ($LASTEXITCODE) { throw 'Resolve the SCAD checkout mismatch before testing the suite.' }
}
if ($Suite -ne 'Desktop') {
    git -C $shared rev-parse HEAD
    if ($LASTEXITCODE) { throw 'Cannot identify the shared checkout.' }
    git -C $shared status --short
    if ($LASTEXITCODE) { throw 'Cannot inspect shared changes.' }
}
$logs = Join-Path $desktop ('target/skill-tests-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($logs)
Write-Host "Logs $logs"
$failures = [Collections.Generic.List[string]]::new()
function Invoke-WorkboxCheck([string]$Name, [string]$Directory, [string[]]$CommandLine) {
    $config = [Diagnostics.ProcessStartInfo]::new()
    $config.FileName = $CommandLine[0]
    $config.WorkingDirectory = $Directory
    $config.UseShellExecute = $false
    $config.CreateNoWindow = $true
    $config.RedirectStandardOutput = $true
    $config.RedirectStandardError = $true
    foreach ($arg in $CommandLine[1..($CommandLine.Length-1)]) { $config.ArgumentList.Add($arg) }
    $log = Join-Path $logs "$Name.log"
    Write-Host "$Name $($CommandLine -join ' ')"
    $process = [Diagnostics.Process]::Start($config)
    try {
        $out = $process.StandardOutput.ReadToEndAsync()
        $err = $process.StandardError.ReadToEndAsync()
        $timeout = !$process.WaitForExit($TimeoutSeconds * 1000)
        if ($timeout) {
            $process.Kill($true)
            if (!$process.WaitForExit(5000)) { throw "$Name did not stop." }
        }
        if (!$out.Wait(5000) -or !$err.Wait(5000)) { throw "Timed out reading $Name output." }
        $text = $out.Result + [Environment]::NewLine + $err.Result
        Set-Content -LiteralPath $log -Value $text
        if ($timeout) { throw "Timeout in $Name. Inspect $log" }
        if ($process.ExitCode -ne 0 -or ($Name.EndsWith('-test') -and $text -notmatch 'test result: ok\. [1-9][0-9]* passed')) {
            $failures.Add($Name)
            Get-Content -LiteralPath $log -Tail 12
            Write-Warning "Failed or no tests ran. See $log"
        } else {
            Write-Host "Passed $Name"
            Select-String -LiteralPath $log -Pattern '^test result: ok\. [1-9]' | ForEach-Object { Write-Host $_.Line }
        }
    } finally { $process.Dispose() }
}
$flags = @('--locked')
if ($Offline) { $flags += '--offline' }
foreach ($lane in 'Desktop','Shared') {
    if ($Suite -ne 'All' -and $Suite -ne $lane) { continue }
    $dir = if ($lane -eq 'Desktop') { $desktop } else { $shared }
    if ($IsWindows) {
        $envRoot = if ($lane -eq 'Desktop') { Join-Path $rootPath 'apps/cad/source' } else { $shared }
        . (Join-Path $envRoot 'tools/env.ps1')
    }
    $packages = @()
    if ($lane -eq 'Shared') {
        foreach ($crate in 'workbox-ui','workbox-viewport','workbox-viewport-gpu','workbox-cad-ui','workbox-scad-ui') {
            $packages += @('-p',$crate)
        }
    }
    if ($Filter) {
        Invoke-WorkboxCheck "$lane-test" $dir (@('cargo','test') + $flags + $packages + $Filter)
        continue
    }
    Invoke-WorkboxCheck "$lane-fmt" $dir (@('cargo','fmt') + $packages + '--check')
    Invoke-WorkboxCheck "$lane-test" $dir (@('cargo','test') + $flags + $packages)
    Invoke-WorkboxCheck "$lane-clippy" $dir (@('cargo','clippy') + $flags + $packages + @('--all-targets','--no-deps','--','-D','warnings'))
    if ($lane -eq 'Desktop') {
        Invoke-WorkboxCheck 'printer-catalog' $dir @('node','printer-models.mjs')
        Invoke-WorkboxCheck 'desktop-build' $dir (@('cargo','build') + $flags)
    }
}
if ($failures.Count) { throw "Failed checks $($failures -join ', '). See $logs" }
