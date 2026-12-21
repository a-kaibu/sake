/*
 * プロセスで最初の user32 の関数としての GetSystemMetrics(SM_MOUSEPRESENT) の縦断シナリオ (user32)。古いゲームは
 * 起動して最初にマウスがあるかを問う。プロセスで最初の GetSystemMetrics は最後のエラーを 0 にする (guest/metricfirst.golden)。
 *
 * 最後のエラーを 1234 にして GetSystemMetrics(SM_MOUSEPRESENT) を呼び、答えと後の最後のエラーを書く。二度目と、
 * SM_CXSCREEN が画面の幅か (正か) と後の最後のエラーも書く。
 */
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define SM_MOUSEPRESENT 19

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncemouse: start\r\n");
    SetLastError(MARK);
    put_value("mouse", (DWORD)GetSystemMetrics(SM_MOUSEPRESENT));
    SetLastError(MARK);
    put_value("mouse.again", (DWORD)GetSystemMetrics(SM_MOUSEPRESENT));
    SetLastError(MARK);
    put_value("screen", (DWORD)(GetSystemMetrics(0) > 0));
    put("oncemouse: exit\r\n");
    ExitProcess(42);
}
