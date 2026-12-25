# sfc (Windows のファイルの保護) の測定

## SfcIsFileProtected (guest/instcalls.golden、2026-12-22、日本語版 Windows 808、体験版 c02c)

- LoadLibraryA("sfc.dll") は成功し、最後のエラーを変えない。
- 守られているファイル (C:\Windows\System32\kernel32.dll) は TRUE で、最後のエラーは 0。
- 無いファイル、C:\Program Files の下、C:\Windows の下の無い名前、相対の名前、守られていない在るファイルは FALSE で、最後のエラーは ERROR_ACCESS_DENIED (5)。
- CI の Windows Server 2025 では、同じ FALSE の最後のエラーが ERROR_FILE_NOT_FOUND (2) (guest/windows-2025/instcalls.diff)。
- 体験版は、写す先のファイルごとに NULL のハンドルで一度ずつ呼ぶ。

## export の名前 (guest/exportssfc.golden、2026-12-22、日本語版 Windows 808)

- sfc.dll は functions=0x10、names=7。SRSetRestorePoint は A・W の付かない名前も持つ。guest/exports.golden と別の時に測ったので別の golden に置き、build.rs が一つの表にする。
