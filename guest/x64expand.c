/*
 * x64 のアプリが呼ぶ ExpandEnvironmentStringsW: 書いた変数と無い変数の展開と、書き先の大きさごとの答え。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetEnvironmentVariableW(const unsigned short *name, const unsigned short *value);
IMPORT DWORD WINAPI ExpandEnvironmentStringsW(const unsigned short *source, unsigned short *dest, DWORD size);

static unsigned short room[64];

static void text(void) {
    static char narrow[65];
    int i;
    for (i = 0; i < 64 && room[i] != 0; i++) {
        narrow[i] = (char)room[i];
    }
    narrow[i] = 0;
    put("text=");
    put(narrow);
    put("\r\n");
}

static void one(const unsigned short *source, DWORD size) {
    int i;
    for (i = 0; i < 64; i++) {
        room[i] = i < 63 ? '.' : 0;
    }
    SetLastError(1234);
    line("needed", ExpandEnvironmentStringsW(source, size == 0 ? NULL : room, size));
    line("error", GetLastError());
    text();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("set", SetEnvironmentVariableW(L"SAKEGUEST_VALUE", L"xyz"));
    one(L"a%sakeguest_value%b", 64);
    one(L"a%sakeguest_value%b", 6);
    one(L"a%sakeguest_value%b", 5);
    one(L"a%sakeguest_value%b", 3);
    one(L"a%sakeguest_value%b", 1);
    one(L"a%sakeguest_value%b", 0);
    one(L"abcdef%sakeguest_value%", 4);
    one(L"a%SAKEGUEST_NONE%b", 4);
    one(L"a%SAKEGUEST_NONE%b", 64);
    one(L"a%%b", 64);
    ExitProcess(42);
}
