$ErrorActionPreference = 'Stop'
$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition

$download = @{
  PackageName    = $env:ChocolateyPackageName
  FileFullPath   = Join-Path $toolsDir 'kimoyo.exe'
  Url64bit       = 'https://github.com/pulkitxm/kimoyo/releases/download/v@VERSION@/kimoyo-windows-x86_64.exe'
  Checksum64     = '@SHA256_WINDOWS_X86_64@'
  ChecksumType64 = 'sha256'
}
Get-ChocolateyWebFile @download
