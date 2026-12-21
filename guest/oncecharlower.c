/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、CharLowerA が
 * 済ませないかの縦断シナリオ (user32)。体験版 c02c の子 (Inno Setup の trial.tmp) は LoadIconA の後で OemToCharA と
 * CharLowerA を呼び、GetClassInfoA・RegisterClassA の後で最初に GetSystemMetrics を呼ぶ。
 *
 * 最後のエラーを 1234 にして CharLowerA (ASCII の道を小文字にする) を呼び、答えと後の最後のエラーを書く。次に最後のエラーを 1234 にして
 * AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT char *WINAPI CharLowerA(char *text);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    static char text[] = "C:\\SAKE\\Trial.EXE";
    char *got;
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncecharlower: start\r\n");
    SetLastError(MARK);
    got = CharLowerA(text);
    put_value("lower.error", GetLastError());
    put_value(" same", (DWORD)(got == text));
    put(" text=");
    put(text);
    put("\r\n");
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncecharlower: end\r\n");
    ExitProcess(42);
}
