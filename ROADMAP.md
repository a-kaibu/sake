# 対応状況

🟢 確認済み（記載の範囲） / 🟡 一部対応 / 🔴 対応なし

- 🟢 Windows x86（32 ビット PE）の CLI 実行
- 🟢 Win32 基本 API（ファイル読み書き・待機など、確認済みケース）
- 🟢 日本語 CP932 変換
- 🟡 USER32 / GDI
- 🟡 DirectDraw 7
- 🟡 Direct3D 7
- 🟡 WinMM / DirectSound（PCM 出力まで）
- 🟢 Wasm バックエンド（参照実行と照合）
- 🟢 組み込み用 Session（時刻付き入力・画面・PCM）
- 🔴 標準 CLI の画面表示・GUI 操作・スピーカー出力
- 🔴 OpenGL
- 🔴 Winsock
- 🟡 Linux i386（静的リンクの、標準入出力だけを使うコマンド。`sake linux`）
- 🔴 Windows x64 / ARM のゲスト実行

[API の台帳](docs/apis.toml) / [Windows 実機比較](scripts/ci/windows.sh) / [倉庫番（台本入力）](docs/sokoban.md)
