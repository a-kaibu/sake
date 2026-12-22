/*
 * コンソールの入力と出力のコードページを変える関数 (kernel32 の SetConsoleCP・SetConsoleOutputCP) の縦断シナリオ。使えるコードページは
 * それぞれの側だけに入り、使えない番号は前の値を残す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
IMPORT BOOL WINAPI SetConsoleCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleOutputCP(DWORD page);

#define SENTINEL 0x1234u

static void after(BOOL done) {
    DWORD error = GetLastError();
    line("", (DWORD)done);
    line(" error", error);
    line(" input", GetConsoleCP());
    line(" output", GetConsoleOutputCP());
}

void entry(void) {
    static const DWORD pages[] = {0, 1, 2, 3, 42, 437, 932, 1200, 1201, 1252, 65000, 65001, 99999, 0xFFFFFFFFu, 0x101F4u, 850, 12000, 1251, 936, 949, 950, 20127, 28591, 37, 874, 1250, 1253, 1254, 1255, 1256, 1257, 1258, 1361, 10000, 12345, 20932, 50220, 51932, 54936, 65535};
    DWORD input = GetConsoleCP();
    DWORD output = GetConsoleOutputCP();
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 起動した者の chcp に依らないように、決まった番号から始める。 */
    SetConsoleCP(437);
    SetConsoleOutputCP(437);
    for (i = 0; i < sizeof pages / sizeof pages[0]; i++) {
        put("input ");
        put_hex(pages[i]);
        SetLastError(SENTINEL);
        after(SetConsoleCP(pages[i]));
        put("output ");
        put_hex(pages[i]);
        SetLastError(SENTINEL);
        after(SetConsoleOutputCP(pages[i]));
    }
    SetConsoleCP(input);
    SetConsoleOutputCP(output);
    ExitProcess(42);
}
