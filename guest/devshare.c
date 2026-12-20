/*
 * デバイスの名前空間の、デバッガを探す名前を共有の読み込みで開く縦断シナリオ (kernel32 の CreateFileA)。古い体験版は
 * 起動で \\.\SICE などを GENERIC_READ | GENERIC_WRITE・FILE_SHARE_READ・OPEN_EXISTING・FILE_ATTRIBUTE_NORMAL で
 * 開いて、デバッガが無いことを確かめる。
 *
 * - <名前>: 開いた答えが INVALID_HANDLE_VALUE か、最後のエラー (前に 1234 にする)。開けたら閉じる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)

static const char *const NAMES[] = {
    "\\\\.\\SICE", "\\\\.\\NTICE", "\\\\.\\DBXSTAND", "\\\\.\\EXSTAND", "\\\\.\\TRW",
    "\\\\.\\FILEVXD", "\\\\.\\FILEMON", "\\\\.\\REGVXD", "\\\\.\\REGMON",
};

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("devshare: start\r\n");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        HANDLE file;
        SetLastError(MARK);
        file = CreateFileA(NAMES[i], 0xC0000000u, 1, NULL, 3, 0x80, NULL);
        put(NAMES[i] + 4);
        put(".invalid=");
        put_hex(file == INVALID);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        if (file != INVALID) {
            CloseHandle(file);
        }
    }
    put("devshare: exit\r\n");
    ExitProcess(42);
}
