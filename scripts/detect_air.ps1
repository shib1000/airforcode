# Print the matching GitHub release URL. No downloads or filesystem changes.
param([string] $Version = '0.3.0')

if ($args.Count -or $Version -cnotmatch '\Av?(0\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))\z') {
    [Console]::Error.WriteLine('Usage: .\detect_air.ps1 [-Version 0.x.y]')
    exit 2
}
$Version = $Matches[1]
$arch = $env:PROCESSOR_ARCHITEW6432
if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
if ($env:OS -ne 'Windows_NT' -or $arch -ne 'AMD64') {
    [Console]::Error.WriteLine('No AIR binary for this OS or processor. Expected x64 Windows.')
    exit 2
}

"https://github.com/shib1000/airforcode/releases/download/v$Version/airforcode-v$Version-windows-x86_64.zip"
