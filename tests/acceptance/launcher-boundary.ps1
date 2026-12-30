#requires -Version 7.0
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$launcher = Join-Path $project 'scripts/workbench-start.ps1'
$case = Join-Path $project "target-windows/acceptance-launcher-tests/$([guid]::NewGuid())"
$runtime = Join-Path $case 'runtime'
$root = Join-Path $case 'new-data'
New-Item -ItemType Directory -Path $runtime -Force | Out-Null
foreach ($missing in @('nai-workbench.exe', 'nai-live-control.exe', 'nai-stream-audio-output.exe')) {
  $output = & pwsh -NoProfile -File $launcher -DataRoot $root -RuntimeDir $runtime 2>&1 | Out-String
  if ($LASTEXITCODE -eq 0 -or $output -notmatch 'NAI_PROGRAM_MISSING' -or $output -notmatch [regex]::Escape($missing)) {
    throw "Unexpected launcher result for $missing. $output"
  }
  if (Test-Path -LiteralPath $root) { throw 'Launcher initialized data without a complete runtime.' }
  New-Item -ItemType File -Path (Join-Path $runtime $missing) | Out-Null
}
Write-Output 'PASS: all three missing-program cases fail before data initialization'
