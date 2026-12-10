param(
    [Parameter(Mandatory=$true)][string]$Desktop,
    [Parameter(Mandatory=$true)][string]$Engine,
    [Parameter(Mandatory=$true)][string]$Foundation
)
$ErrorActionPreference = 'Stop'
# The V6 shell is a single-room AV workbench; engine/foundation are no longer
# separate desktop smoke dependencies. Keep the parameters for callers but only
# require the delivered desktop binary itself.
if (!(Test-Path -LiteralPath $Desktop -PathType Leaf) -or ![IO.Path]::IsPathFullyQualified($Desktop)) { throw 'RF01_BINARY_REQUIRED' }
# Verify the shipped image's PE subsystem, rather than relying only on source attributes.
$image = [IO.File]::ReadAllBytes($Desktop)
$pe = [BitConverter]::ToInt32($image, 0x3c)
if ([BitConverter]::ToUInt16($image, $pe + 24 + 68) -ne 2) { throw 'RF01_DESKTOP_REQUIRES_GUI_SUBSYSTEM' }
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ('nai-workbench-smoke-' + [guid]::NewGuid().ToString('N'))
$info = [Diagnostics.ProcessStartInfo]::new()
$info.FileName = $Desktop
$info.ArgumentList.Add('--smoke')
$info.ArgumentList.Add('--data-root')
$info.ArgumentList.Add($testRoot)
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardOutput = $true
$info.RedirectStandardError = $true
try { [IO.Directory]::CreateDirectory($testRoot) | Out-Null } catch { throw 'RF01_TEST_ROOT_FAILED' }
$process = [Diagnostics.Process]::new()
$process.StartInfo = $info
try {
    if (!$process.Start()) { throw 'RF01_DESKTOP_START_FAILED' }
    $output = $process.StandardOutput.ReadToEndAsync()
    $errors = $process.StandardError.ReadToEndAsync()
    if (!$process.WaitForExit(30000)) { $process.Kill($true); $process.WaitForExit(); throw 'RF01_DESKTOP_SMOKE_TIMEOUT' }
    $text = $output.GetAwaiter().GetResult()
    $safeErrors = $errors.GetAwaiter().GetResult()
    if ($process.ExitCode -ne 0 -or !$text.Contains('WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok')) {
        throw ('RF01_DESKTOP_SMOKE_FAILED: exit=' + $process.ExitCode + '; ' + $safeErrors)
    }
    Write-Output $text.Trim()
} finally {
    if ($process.Id -and !$process.HasExited) { $process.Kill($true); $process.WaitForExit() }
    $process.Dispose()
    try { [IO.Directory]::Delete($testRoot, $true) } catch { }
}
