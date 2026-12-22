/*
 * kernel32 と user32 と gdi32 だけを import したプロセス (guest/richview.c・richja.c と同じ) で、riched20.dll と riched32.dll を体験版 c02c と
 * 同じ順に読み込み、その度に、どの DLL が読み込まれているかを書くゲスト (書き方は guest/richwiz.c)。import を残すための番地は
 * volatile の変数に書くだけで呼ばない。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetStockObject(int object);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static void *volatile keep[2];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void known(const char *when) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "msls31.dll", "comctl32.dll", "uxtheme.dll", "riched20.dll", "riched32.dll",
        "msftedit.dll", "mpr.dll", "version.dll",
    };
    DWORD i;
    put(when);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        put(" ");
        put(names[i]);
        put("=");
        put_hex((DWORD)(GetModuleHandleA(names[i]) != NULL));
    }
    put("\r\n");
}

static HANDLE load(const char *name) {
    HANDLE loaded;
    SetLastError(MARK);
    loaded = LoadLibraryA(name);
    put("load.");
    put(name);
    put_value("", (DWORD)(loaded != NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    return loaded;
}

void entry(void) {
    HANDLE rich20;
    HANDLE rich32;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richbare: start\r\n");
    keep[0] = (void *)&GetStockObject;
    keep[1] = (void *)&GetSystemMetrics;
    rich20 = load("RICHED20.DLL");
    known("riched20");
    rich32 = load("RICHED32.DLL");
    known("riched32");
    put_value("same", (DWORD)(rich20 == rich32));
    put_value(" again", (DWORD)(LoadLibraryA("RICHED20.DLL") == rich20));
    put("\r\n");
    put("richbare: end\r\n");
    ExitProcess(42);
}
