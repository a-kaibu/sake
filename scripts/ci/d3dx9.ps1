# Windows 実機のジョブに d3dx9_35.dll (32 ビット) を入れる。Windows に付かない再頒布の DLL で、guest/asmps10.c が
# import する。Microsoft の再頒布の書庫から取り出し、日本語版 Windows (808) の C:\Windows\SysWOW64 のファイルと同じ
# SHA-256 のものだけを置く。リポジトリには入れない。
$ErrorActionPreference = 'Stop'
$name = 'd3dx9_35.dll'
$want = '2198022938156B790E9CFB0F7997494B66A11A1AD49B395BE58251D635B66B26'
$target = Join-Path $env:WINDIR "SysWOW64\$name"
if (Test-Path $target) {
  $have = (Get-FileHash -Algorithm SHA256 $target).Hash
  if ($have -ne $want) { throw "$target は Windows 実機 (808) のものと違う: $have" }
  Write-Output "$target は既にある (同じ SHA-256)"
  exit 0
}
$url = 'https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/Aug2007_d3dx9_35_x86.cab'
$folder = Join-Path $env:RUNNER_TEMP 'd3dx9'
New-Item -ItemType Directory -Force $folder | Out-Null
$cab = Join-Path $folder 'd3dx9_35.cab'
Invoke-WebRequest -Uri $url -OutFile $cab -MaximumRetryCount 4 -RetryIntervalSec 5
$sum = (Get-FileHash -Algorithm SHA256 $cab).Hash
if ($sum -ne '4914D2B5C3251B00C0CC236F51AFE469728D92B50C953C66D213F079AC928EAC') { throw "$url の SHA-256 が違う: $sum" }
& "$env:WINDIR\System32\expand.exe" $cab "-F:$name" $folder
if ($LASTEXITCODE -ne 0) { throw 'expand が失敗した' }
$file = Join-Path $folder $name
$have = (Get-FileHash -Algorithm SHA256 $file).Hash
if ($have -ne $want) { throw "$name は Windows 実機 (808) のものと違う: $have" }
Copy-Item $file $target
Write-Output "$target を入れた"
