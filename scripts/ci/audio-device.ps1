# Windows 実機のジョブに仮想の音声装置 (Scream、署名つきの WaveRT ドライバ) を入れる。
# CI の Windows には音声の装置が無く、waveOut の振る舞い (guest/audio.golden) を実機で確かめられない。
# 取得するものは版と SHA-256 で固定する (使用者の判断 2026-11-28: CI に仮想の音声装置を入れる)。
$ErrorActionPreference = 'Stop'
$url = 'https://github.com/duncanthrax/scream/releases/download/4.0/Scream4.0.zip'
$sha256 = 'FA33E25F9A46C61E4E0CD83362C51C3D2A45C6FE4091AAD7507E240E40F1A520'
$dir = Join-Path $env:RUNNER_TEMP 'scream'
$zip = Join-Path $env:RUNNER_TEMP 'Scream4.0.zip'
Invoke-WebRequest -Uri $url -OutFile $zip
$got = (Get-FileHash -Algorithm SHA256 $zip).Hash
if ($got -ne $sha256) { throw "Scream4.0.zip の SHA-256 が違う: $got" }
Expand-Archive -Path $zip -DestinationPath $dir -Force
$driver = Join-Path $dir 'Install\driver\x64'
# ドライバの署名者を、使い捨ての CI の機械でだけ信頼する (確認の窓を出さずに入れるため)。
$cert = (Get-AuthenticodeSignature (Join-Path $driver 'Scream.sys')).SignerCertificate
$store = New-Object System.Security.Cryptography.X509Certificates.X509Store('TrustedPublisher', 'LocalMachine')
$store.Open('ReadWrite')
$store.Add($cert)
$store.Close()
Push-Location $driver
& (Join-Path $dir 'Install\helpers\devcon-x64.exe') install Scream.inf '*Scream'
if ($LASTEXITCODE -ne 0) { throw "devcon が失敗した: $LASTEXITCODE" }
Pop-Location
Set-Service -Name Audiosrv -StartupType Automatic
Start-Service -Name Audiosrv
Get-CimInstance Win32_SoundDevice | Format-Table Name, Status
