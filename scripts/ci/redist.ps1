# Windows 実機のジョブに、Windows に付かない DirectX の再頒布の DLL (32 ビット) を一つ入れる。Microsoft の再頒布の書庫から取り出し、
# 測った DLL と同じ SHA-256 のものだけを SysWOW64 に置く。リポジトリには入れない。
#   redist.ps1 -Name <DLL> -Want <DLL の SHA-256> -Cab <書庫の名前> -CabSum <書庫の SHA-256>
param(
  [Parameter(Mandatory)][string]$Name,
  [Parameter(Mandatory)][string]$Want,
  [Parameter(Mandatory)][string]$Cab,
  [Parameter(Mandatory)][string]$CabSum
)
$ErrorActionPreference = 'Stop'
$target = Join-Path $env:WINDIR "SysWOW64\$Name"
if (Test-Path $target) {
  $have = (Get-FileHash -Algorithm SHA256 $target).Hash
  if ($have -ne $Want) { throw "$target は測った DLL と違う: $have" }
  Write-Output "$target は既にある (同じ SHA-256)"
  exit 0
}
$url = "https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/$Cab"
$folder = Join-Path $env:RUNNER_TEMP ([IO.Path]::GetFileNameWithoutExtension($Name))
New-Item -ItemType Directory -Force $folder | Out-Null
$archive = Join-Path $folder $Cab
Invoke-WebRequest -Uri $url -OutFile $archive -MaximumRetryCount 4 -RetryIntervalSec 5
$sum = (Get-FileHash -Algorithm SHA256 $archive).Hash
if ($sum -ne $CabSum) { throw "$url の SHA-256 が違う: $sum" }
& "$env:WINDIR\System32\expand.exe" $archive "-F:$Name" $folder
if ($LASTEXITCODE -ne 0) { throw 'expand が失敗した' }
$file = Join-Path $folder $Name
$have = (Get-FileHash -Algorithm SHA256 $file).Hash
if ($have -ne $Want) { throw "$Name は測った DLL と違う: $have" }
Copy-Item $file $target
Write-Output "$target を入れた"
