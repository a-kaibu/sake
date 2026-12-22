# gdiplus (GDI+) の測定

## GdiplusStartup・GdiplusShutdown (gdipstart.golden、808、2026-12-21)

- 起動の構造が NULL なら InvalidParameter (2)、版 0・4・0xFFFFFFFF は UnsupportedGdiplusVersion (17)。版 1 で裏のスレッドを抑えて出力の構造が
  NULL なら InvalidParameter。どれも印と最後のエラーを変えない。
- 版 1・2・3 は起動でき、印は 0 でなく、起動ごとに違う。SuppressExternalCodecs は答えを変えない。
- 最後のエラーは、起動していないときの起動だけが 0 にする。起動の数は GdiplusShutdown のたびに、印が 0 でも一つ減る: 0 の印で二度
  終えたぶん、版 2・3 の印を終えないうちに no_codecs_first の起動が初めての起動に戻り、最後のエラーが 0 になった。
- 裏のスレッドを抑えない起動は出力の構造 (NotificationHook・NotificationUnhook) を書かない。
- GdiplusShutdown は最後のエラーを変えない。
