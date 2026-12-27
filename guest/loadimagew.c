/*
 * LoadImageW の、共有の 16x16 のアイコンを読む呼び出し (user32)。
 *
 * - small.*: 資源の番号 101 のアイコンを 16x16 と LR_SHARED で二度読む。
 * - none.*: 資源の無いモジュール (kernel32) ではなく、無い番号を読む。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadImageW(HINSTANCE instance, const unsigned short *name, UINT type, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);

#define MARK 1234u
#define LR_SHARED_ 0x8000u

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static HANDLE load(void) {
    return LoadImageW(GetModuleHandleA(NULL), (const unsigned short *)101, 1, 16, 16, LR_SHARED_);
}

void entry(void) {
    HANDLE first, again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadimagew: start\r\n");
    SetLastError(MARK);
    first = load();
    row("small.loaded", first != NULL);
    again = load();
    row("small.same", first == again);
    row("small.destroy", (DWORD)DestroyIcon(first));
    row("small.destroy_again", (DWORD)DestroyIcon(first));
    put("loadimagew: end\r\n");
    ExitProcess(42);
}
