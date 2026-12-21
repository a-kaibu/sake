/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、CharPrevA が
 * 済ませないかの縦断シナリオ (user32)。体験版 c02c (Inno Setup の起動の部分) は LoadStringA と CharPrevA の後で最初に
 * CreateWindowExA (STATIC) を呼ぶ。
 *
 * 最後のエラーを 1234 にして CharPrevA (ASCII の道の終わりから一つ前) を呼び、返した位置と後の最後のエラーを書く。次に
 * 最後のエラーを 1234 にして AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT char *WINAPI CharPrevA(const char *start, const char *current);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    static const char path[] = "C:\\sake\\trial.exe";
    RECT rect = {0, 0, 640, 480};
    const char *prev;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncecharprev: start\r\n");
    SetLastError(MARK);
    prev = CharPrevA(path, path + 8);
    put_value("prev.error", GetLastError());
    put_value(" at", (DWORD)(prev - path));
    put("\r\n");
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncecharprev: end\r\n");
    ExitProcess(42);
}
