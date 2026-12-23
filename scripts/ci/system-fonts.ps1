# Windows 実機のジョブに機械のフォント (msgothic.ttc: MS Gothic・MS UI Gothic・MS PGothic) をシステムのフォントとして入れる。
# 日本語版 Windows (808) は C:\Windows\Fonts に同じファイル (同じ SHA-256、scripts/ci/fonts.sh) を持つ。CI の windows-2025
# (英語版) に無ければ、同じファイルを置いて登録し、AddFontResourceW で今の session に読ませる (再起動を待たない)。
$ErrorActionPreference = 'Stop'
bash scripts/ci/fonts.sh outlines
if ($LASTEXITCODE -ne 0) { throw 'scripts/ci/fonts.sh が失敗した' }
$name = 'msgothic.ttc'
$source = Join-Path (Get-Location) "target\fonts\$name"
$target = Join-Path $env:WINDIR "Fonts\$name"
$want = (Get-FileHash -Algorithm SHA256 $source).Hash
if (Test-Path $target) {
  $have = (Get-FileHash -Algorithm SHA256 $target).Hash
  if ($have -ne $want) { throw "$target は Windows 実機 (808) のものと違う: $have" }
  Write-Output "$target は既にある (同じ SHA-256)"
  exit 0
}
Copy-Item $source $target
$key = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts'
Set-ItemProperty -Path $key -Name 'MS Gothic & MS UI Gothic & MS PGothic (TrueType)' -Value $name
Add-Type -Namespace Sake -Name Fonts -MemberDefinition '[DllImport("gdi32.dll", CharSet = CharSet.Unicode)] public static extern int AddFontResourceW(string file);'
$faces = [Sake.Fonts]::AddFontResourceW($target)
if ($faces -ne 3) { throw "AddFontResourceW($target) が $faces の面を足した (3 のはず)" }
Write-Output "$target を入れた (面 $faces)"
