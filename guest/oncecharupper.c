/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、CharUpperA が
 * 済ませないかの縦断シナリオ (user32)。体験版 0b71 は wsprintfA・RegisterClassA・LoadIconA・LoadCursorA・CharUpperA の後で
 * 最初に AdjustWindowRectEx を呼ぶ。
 *
 * 最後のエラーを 1234 にして CharUpperA (ASCII の文字列) を呼び、後の最後のエラーを書く。次に最後のエラーを 1234 にして
 * AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT LPSTR WINAPI CharUpperA(LPSTR text);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    char text[9] = "sake.ini";
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncecharupper: start\r\n");
    SetLastError(MARK);
    CharUpperA(text);
    put_value("upper.error", GetLastError());
    put(" text=");
    put(text);
    put("\r\n");
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncecharupper: end\r\n");
    ExitProcess(42);
}
