# mpr の実機の記録

## WNetGetUniversalNameA・W (guest/wnetname.golden・x64wnetname.golden、CI の windows-2025)

- 調べる順は、道筋が NULL (ERROR_INVALID_ADDRESS)、ASCII のドライブの文字と `:` で始まるか (ERROR_BAD_DEVICE)、大きさの出力が NULL (ERROR_INVALID_ADDRESS)、段が 1 か 2 か (ERROR_INVALID_LEVEL)。
- 網のドライブでなければ ERROR_NOT_CONNECTED。ドライブが在るか、道筋が在るかは見ない。
- UNC の道筋は、相手が在っても (`\\localhost\C$`) ERROR_BAD_DEVICE。
- どの場合も、最後のエラーは戻り値と同じで、入れ物と大きさの出力は変えない。
