# Windows 実機のジョブに仮想の音声装置 (Scream 3.6、署名つきの WaveRT ドライバ。4.0 は windows-2025 で devcon が確認の窓で止まった) を入れる。
# CI の Windows には音声の装置が無く、waveOut の振る舞い (guest/audio.golden) を実機で確かめられない。
# 取得するものは版と SHA-256 で固定する (使用者の判断 2026-11-28: CI に仮想の音声装置を入れる)。
$ErrorActionPreference = 'Stop'
$url = 'https://github.com/duncanthrax/scream/releases/download/3.6/Scream3.6.zip'
$sha256 = '25EA5E778B4E6995A98D448B9B5F6D321F681663F1AEEEC69D8E63183D008B19'
$dir = Join-Path $env:RUNNER_TEMP 'scream'
$zip = Join-Path $env:RUNNER_TEMP 'Scream3.6.zip'
Invoke-WebRequest -Uri $url -OutFile $zip
$got = (Get-FileHash -Algorithm SHA256 $zip).Hash
if ($got -ne $sha256) { throw "Scream3.6.zip の SHA-256 が違う: $got" }
Expand-Archive -Path $zip -DestinationPath $dir -Force
$driver = Join-Path $dir 'Install\driver'
# ドライバの署名者を、使い捨ての CI の機械でだけ信頼する (確認の窓を出さずに入れるため)。
$store = New-Object System.Security.Cryptography.X509Certificates.X509Store('TrustedPublisher', 'LocalMachine')
$store.Open('ReadWrite')
# (ドライバと目録の両方の署名者: どちらかが無いと、インストールが確認の窓で止まる)
foreach ($file in 'Scream.sys', 'scream.cat') {
  $cert = (Get-AuthenticodeSignature (Join-Path $driver $file)).SignerCertificate
  if ($null -eq $cert) { throw "$file に署名が無い" }
  $store.Add($cert)
}
$store.Close()
Push-Location $driver
& (Join-Path $dir 'Install\helpers\devcon.exe') install Scream.inf '*Scream'
if ($LASTEXITCODE -ne 0) { throw "devcon が失敗した: $LASTEXITCODE" }
Pop-Location
Set-Service -Name Audiosrv -StartupType Automatic
Start-Service -Name Audiosrv
Get-CimInstance Win32_SoundDevice | Format-Table Name, Status
