/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、OemToCharA が
 * 済ませないかの縦断シナリオ (user32)。体験版 c02c の子 (Inno Setup の trial.tmp) は LoadIconA の後で OemToCharA と
 * CharLowerA を呼び、GetClassInfoA・RegisterClassA の後で最初に GetSystemMetrics を呼ぶ。
 *
 * 最後のエラーを 1234 にして OemToCharA (ASCII の道を写す) を呼び、答えと後の最後のエラーを書く。次に最後のエラーを 1234 にして
 * AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI OemToCharA(const char *source, char *dest);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    static const char source[] = "C:\\sake\\trial.exe";
    char dest[32];
    BOOL got;
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("onceoemtochar: start\r\n");
    SetLastError(MARK);
    got = OemToCharA(source, dest);
    put_value("oem.error", GetLastError());
    put_value(" returned", (DWORD)got);
    put(" text=");
    put(dest);
    put("\r\n");
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("onceoemtochar: end\r\n");
    ExitProcess(42);
}
