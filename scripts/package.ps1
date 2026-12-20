# Run from the repository root with PowerShell 7.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [Parameter(Mandatory)][ValidateRange(1,2147483647)][int]$Number
)
$ErrorActionPreference = 'Stop'
$sha = git rev-parse HEAD
if ($LASTEXITCODE) { throw 'Cannot determine commit' }
$target = [IO.Path]::GetFullPath('target')
$dist = Join-Path $target 'dist'
$stage = Join-Path $target 'package'
New-Item -ItemType Directory -Force $dist,$stage | Out-Null
$rc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\rc.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$rc) { throw 'Install Windows SDK with the x64 resource compiler' }
$fields = $Version.Replace('.', ',')
$source = Join-Path $stage 'version.rc'
$res = Join-Path $stage 'version.res'
@"
1 VERSIONINFO
FILEVERSION $fields,0
PRODUCTVERSION $fields,0
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "WindShell - Windbar"
      VALUE "FileVersion", "$Version"
      VALUE "OriginalFilename", "windbar.exe"
      VALUE "ProductName", "WindShell"
      VALUE "ProductVersion", "$Version+build.$Number.$($sha.Substring(0, 8))"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"@ | Set-Content -LiteralPath $source -Encoding ascii
& $rc.FullName /nologo "/fo$res" $source
if ($LASTEXITCODE) { throw 'Resource compilation failed' }
# Cargo otherwise cannot detect a change in the contents of the .res file.
$resource = Join-Path $stage "windbar-$Version-$sha.res"
Copy-Item -LiteralPath $res -Destination $resource
cargo rustc --release --locked --target-dir "$stage\build" --bin windbar -- -C "link-arg=$resource"
if ($LASTEXITCODE) { throw 'Release build failed' }
$exe = Get-Item "$stage\build\release\windbar.exe"
if ($exe.VersionInfo.FileVersion -ne $Version) { throw 'Executable version mismatch' }
$info = Join-Path $stage 'VERSION.txt'
"WindShell $Version / Windows x64 / build $Number / commit $sha" | Set-Content $info -Encoding ascii
$zip = Join-Path $dist "WindShell-v$Version-windows-x64.zip"
Compress-Archive -LiteralPath @($exe.FullName, 'LICENSE', 'README.md', 'README.ru.md', $info) -DestinationPath $zip -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $(Split-Path $zip -Leaf)" | Set-Content "$zip.sha256" -Encoding ascii
Write-Output $zip
