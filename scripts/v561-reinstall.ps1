#requires -Version 7.0
<# Stage the current AV workbench in a new directory; preserve existing installations and data. #>
param(
  [string]$RuntimeSource = "",
  [Parameter(Mandatory)][string]$RuntimeDir,
  [string]$DataRoot = "",
  [string]$Profile = ""
)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
if (!$RuntimeSource) {
  $RuntimeSource = Join-Path $project 'target-windows/build/debug'
}
$source = (Resolve-Path -LiteralPath $RuntimeSource).Path
$runtime = [IO.Path]::GetFullPath($RuntimeDir)
if (Test-Path -LiteralPath $runtime) {
  throw "请选择尚不存在的运行目录。现有目录保持原样：$runtime"
}
if ($Profile) {
  $Profile = (Resolve-Path -LiteralPath $Profile).Path
}
$programs = @('nai-v561-voice-workbench.exe', 'v561_live_control.exe', 'nai-v561-stream-audio-output.exe')
foreach ($program in $programs) {
  if (!(Test-Path -LiteralPath (Join-Path $source $program) -PathType Leaf)) {
    throw "缺少构建产物：$program"
  }
}
New-Item -ItemType Directory -Path $runtime | Out-Null
foreach ($program in $programs) {
  Copy-Item -LiteralPath (Join-Path $source $program) -Destination $runtime
}
& (Join-Path $PSScriptRoot 'v561-start.ps1') -RuntimeDir $runtime -DataRoot $DataRoot -Profile $Profile
