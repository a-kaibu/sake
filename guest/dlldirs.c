/*
 * DLL の探し方を狭める kernel32 の SetDefaultDllDirectories のゲスト。旗の値ごとの返り値と最後のエラー、狭めた後の
 * 読み込んである DLL の読み込みを書く。
 *
 * sake と Windows 実機で標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetDefaultDllDirectories(DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);

#define MARK 1234u

static void set(DWORD flags) {
    BOOL done;
    DWORD error;
    SetLastError(MARK);
    done = SetDefaultDllDirectories(flags);
    error = GetLastError();
    put("set.");
    line("flags", flags);
    line("set.done", (DWORD)done);
    line("set.error", error);
}

static void load(const char *name) {
    HANDLE got;
    DWORD error;
    SetLastError(MARK);
    got = LoadLibraryA(name);
    error = GetLastError();
    put(name);
    line(".loaded", got != NULL);
    put(name);
    line(".error", error);
    put(name);
    line(".same", got == GetModuleHandleA(name));
    if (got != NULL) {
        FreeLibrary(got);
    }
}

void entry(void) {
    static const DWORD flags[] = {0,     1,     0x8,   0x100, 0x200,  0x400,  0x800,  0x1000,
                                  0xA00, 0x1E00, 0x2000, 0x900, 0x1800, 0x10800, 0x80000800u};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(flags) / sizeof(flags[0]); i++) {
        set(flags[i]);
    }
    set(0x800);
    load("kernel32.dll");
    load("advapi32.dll");
    load("nothing_here.dll");
    ExitProcess(42);
}
