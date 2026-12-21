/*
 * デバイスの名前空間 (\\.\) の CreateFileA の縦断シナリオ (kernel32)。古いゲームはデバッガー (SoftICE) の
 * ドライバーの名前 \\.\SICE・\\.\NTICE などを開いて、デバッガーが無いことを確かめる。
 *
 * - <名前>.<開き方>: CreateFileA が INVALID_HANDLE_VALUE か、最後のエラー。開けたら閉じた答えも書く。
 *   開き方は読み書き (GENERIC_READ | GENERIC_WRITE、共有の読み書き)、読むだけ、権利 0。どれも OPEN_EXISTING。
 *
 * 各行の前に最後のエラーを 0x1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define MARK 0x1234u
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define SHARE_READ_WRITE 3u
#define OPEN_EXISTING 3u
#define ATTRIBUTE_NORMAL 0x80u

static void open_device(const char *name, const char *path) {
    static const DWORD access[3] = {GENERIC_READ | GENERIC_WRITE, GENERIC_READ, 0};
    static const char *const label[3] = {".rw", ".read", ".none"};
    int i;
    for (i = 0; i < 3; i++) {
        HANDLE handle;
        SetLastError(MARK);
        handle = CreateFileA(path, access[i], SHARE_READ_WRITE, NULL, OPEN_EXISTING, ATTRIBUTE_NORMAL, NULL);
        put(name);
        put(label[i]);
        put("=");
        put_hex(handle == INVALID_HANDLE_VALUE);
        put(" error=");
        put_hex(GetLastError());
        if (handle != INVALID_HANDLE_VALUE) {
            put(" close=");
            put_hex(CloseHandle(handle));
        }
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("devopen: start\r\n");
    open_device("sice", "\\\\.\\SICE");
    open_device("ntice", "\\\\.\\NTICE");
    open_device("siwvid", "\\\\.\\SIWVID");
    open_device("siwdebug", "\\\\.\\SIWDEBUG");
    open_device("iceext", "\\\\.\\ICEEXT");
    open_device("lower_sice", "\\\\.\\sice");
    open_device("slash_sice", "//./SICE");
    put("devopen: exit\r\n");
    ExitProcess(42);
}
