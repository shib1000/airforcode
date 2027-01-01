$ErrorActionPreference = 'Stop'
$scriptPath = Join-Path $PSScriptRoot '../scripts/detect_air.ps1'
$version = (& ./target/release/airforcode --version) -replace '^airforcode ', ''
$base = 'https://github.com/shib1000/airforcode/releases/download'
if ((& $scriptPath) -cne "$base/v$version/airforcode-v$version-windows-x86_64.zip") {
    throw 'Unexpected Windows release URL'
}
if ((& $scriptPath -Version v0.1.0) -cne "$base/v0.1.0/airforcode-v0.1.0-windows-x86_64.zip") {
    throw 'Incorrect pinned Windows release URL'
}
& $scriptPath -Version '../invalid'
if ($LASTEXITCODE -ne 2) { throw 'Invalid version accepted' }
$env:PROCESSOR_ARCHITEW6432 = 'ARM64'
& $scriptPath
if ($LASTEXITCODE -ne 2) { throw 'Unsupported Windows architecture accepted' }
'Windows release URL checks passed.'
exit 0
