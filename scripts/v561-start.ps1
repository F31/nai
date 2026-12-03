#requires -Version 7.0
<# Start the current Windows AV workbench from one runtime directory. #>
param(
  [string]$DataRoot = "",
  [string]$RuntimeDir = "",
  [string]$Profile = ""
)

$ErrorActionPreference = 'Stop'
if (!$RuntimeDir) {
  $RuntimeDir = Join-Path (Split-Path -Parent $PSScriptRoot) 'target-windows/build/debug'
}
$runtime = [IO.Path]::GetFullPath($RuntimeDir)
$programs = @('nai-v561-voice-workbench.exe', 'v561_live_control.exe', 'nai-v561-stream-audio-output.exe')
foreach ($program in $programs) {
  if (!(Test-Path -LiteralPath (Join-Path $runtime $program) -PathType Leaf)) {
    throw "NAI_V561_PROGRAM_MISSING: $program。请将完整音画程序放入同一运行目录。"
  }
}

$start = [Diagnostics.ProcessStartInfo]::new((Join-Path $runtime $programs[0]))
$start.ArgumentList.Add('--runtime-dir')
$start.ArgumentList.Add($runtime)
if ($DataRoot) {
  $start.ArgumentList.Add('--data-root')
  $start.ArgumentList.Add([IO.Path]::GetFullPath($DataRoot))
}
if ($Profile) {
  $start.ArgumentList.Add('--profile')
  $start.ArgumentList.Add((Resolve-Path -LiteralPath $Profile).Path)
}
[Diagnostics.Process]::Start($start)
