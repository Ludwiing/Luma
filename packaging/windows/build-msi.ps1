# Run in the v0.3.1 source checkout after cargo build --release --locked.
# This script and Luma.wxs can live in a separate checkout.
$ErrorActionPreference = 'Stop'
$root = (Get-Location).ProviderPath
$release = Join-Path $root 'target\release'
$object = Join-Path $release 'Luma.wixobj'
$msi = Join-Path $release 'Luma-v0.3.1-Windows-x64.msi'
if (!(Test-Path -LiteralPath "$release\luma.exe" -PathType Leaf)) {
    throw 'Expected target\release\luma.exe in the current checkout.'
}

$locations = @(
    if ($env:WIX) { Join-Path $env:WIX 'bin' }
    if (${env:ProgramFiles(x86)}) {
        Get-ChildItem -Directory -LiteralPath ${env:ProgramFiles(x86)} -Filter 'WiX Toolset v3*' -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | ForEach-Object { Join-Path $_.FullName 'bin' }
    }
    if (Get-Command candle.exe -CommandType Application -ErrorAction SilentlyContinue) {
        Split-Path (Get-Command candle.exe -CommandType Application).Source
    }
)
$bin = $locations | Where-Object {
    (Test-Path -LiteralPath "$_\candle.exe") -and (Test-Path -LiteralPath "$_\light.exe")
} | Select-Object -First 1
if (!$bin) { throw 'WiX Toolset v3 (candle.exe and light.exe) is required.' }

# One ICO entry containing the original 128 x 128 PNG.
$png = [IO.File]::ReadAllBytes("$root\assets\icon.png")
$header = [byte[]](0,0,1,0,1,0,128,128,0,0,1,0,24,0)
$bytes = $header + [BitConverter]::GetBytes([int]$png.Length) + [BitConverter]::GetBytes(22) + $png
[IO.File]::WriteAllBytes("$release\Luma.ico", [byte[]]$bytes)

& "$bin\candle.exe" -nologo -arch x64 "-dRoot=$root" -out $object "$PSScriptRoot\Luma.wxs"
if ($LASTEXITCODE -ne 0) { throw "candle.exe failed ($LASTEXITCODE)" }
& "$bin\light.exe" -nologo -spdb -out $msi $object
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $msi -PathType Leaf)) {
    throw "light.exe failed ($LASTEXITCODE)"
}
Get-FileHash -Algorithm SHA256 -LiteralPath $msi
