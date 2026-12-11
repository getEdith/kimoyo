$ErrorActionPreference = 'Stop'
$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition

$download = @{
  PackageName    = $env:ChocolateyPackageName
  UnzipLocation  = $toolsDir
  Url64bit       = 'https://github.com/getEdith/kimoyo/releases/download/v@VERSION@/kimoyo-windows-x86_64.zip'
  Checksum64     = '@SHA256_WINDOWS_X86_64@'
  ChecksumType64 = 'sha256'
}
Install-ChocolateyZipPackage @download
