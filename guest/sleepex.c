/*
 * kernel32 の SleepEx の縦断シナリオ (体験版 35b2 の mono が使う)。待っている APC の無いスレッドでは、警告できる待ちも
 * できない待ちも時間が過ぎて 0 を返す。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI GetTickCount(void);

static void sleep(const char *name, DWORD milliseconds, BOOL alertable) {
    DWORD start = GetTickCount(), value, error;
    SetLastError(1234u);
    value = SleepEx(milliseconds, alertable);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    line("  passed", GetTickCount() - start >= (milliseconds / 2));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sleepex: start\r\n");
    sleep("alertable", 90, TRUE);
    sleep("alertable.zero", 0, TRUE);
    sleep("plain", 90, FALSE);
    sleep("plain.zero", 0, FALSE);
    put("sleepex: end\r\n");
    ExitProcess(42);
}
