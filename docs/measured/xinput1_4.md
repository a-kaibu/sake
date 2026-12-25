# XInput 1.4・1.3・9.1.0 の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## export (guest/exportsxinput.golden・ordinals.golden、CI の Windows、2026-12-22)

- 1.3 と 1.4 には名前の無い序数がある。100 は案内のボタンも含む状態。名前のある序数は名前と同じ番地を返す。
- xinput1_3.dll は Windows に付かないので、CI は Microsoft の再頒布の書庫から取り出す (.github/actions/windows-machine)。

## つないだコントローラの無い機械 (guest/xinput.golden・xinputoff.golden、CI の Windows、2026-12-22、masu からの移植)

- 番号 0 から 3 は ERROR_DEVICE_NOT_CONNECTED (0x48F) で、最後のエラーを 0 にする。4 以上の番号、NULL の入れ物、知らない旗は
  ERROR_BAD_ARGUMENTS (0xA0) で、最後のエラーを変えない。
- XInputEnable(FALSE) は、呼んだ DLL の最後のエラーを 0 にする動きだけを止める (値は同じ)。音の装置を尋ねる関数だけは止まらない。
- XInputGetBatteryInformation は、つないでいない番号の入れ物の 2 バイトを 0 にする。装置の種類は見ない。
- XInputGetKeystroke の番号 0xFF は ERROR_EMPTY (0x10D2)。1.3 は番号 0 から 3 で 0 を返し、UserIndex の 1 バイトだけを書く。
- XInputGetDSoundAudioDeviceGuids は、9.1.0 だけが二つの GUID を (どの番号でも) 0 にする。XInputGetAudioDeviceIds は長さも名前も書かない。
- 読み込んだときの最後のエラーは、1.4 が 0x36B7、1.3 が 0、9.1.0 は変えない。
