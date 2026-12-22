/*
 * Common-Controls 6 の manifest のあるプロセスが riched20.dll を読み込んだ後の、版 6 のクラスを初めて問う GetClassInfoA の最後のエラーを測る
 * 縦断シナリオ (user32 の GetClassInfoA)。guest/stdctl.c と guest/clsinit.c は、riched20.dll の無いプロセスの同じ答え。
 *
 * STAGE は、STATIC を問う前にすること: 1 は riched20.dll を読み込むだけ、2 は続けて RichEdit20A も問う、3 は続けて隠れた RichEdit20A も
 * 作る。
 */
#include "out.h"
#include "win.h"
#include "user.h"

#ifndef STAGE
#define STAGE 1
#endif

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT HMODULE WINAPI LoadLibraryA(LPCSTR name);

#define MARK 1234u

static HINSTANCE module;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void ask(const char *name, HINSTANCE instance) {
    WNDCLASSA info;
    BOOL found;
    DWORD error;
    info.style = 0xAAAAAAAAu;
    SetLastError(MARK);
    found = GetClassInfoA(instance, name, &info);
    error = GetLastError();
    put(instance == NULL ? "system " : "own ");
    put(name);
    put_value(" found", found != 0);
    put_value(" error", error);
    put_value(" style", info.style);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clsrich: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("load.riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put("\r\n");
#if STAGE >= 2
    ask("RichEdit20A", NULL);
#endif
#if STAGE >= 3
    put_value("made", CreateWindowExA(0, "RichEdit20A", "", 0x80000000u, 0, 0, 100, 100, NULL, NULL, module, NULL) != NULL);
    put("\r\n");
#endif
    ask("STATIC", NULL);
    ask("STATIC", module);
    ask("LISTBOX", NULL);
    ask("LISTBOX", NULL);
    ask("RichEdit20A", module);
    ask("BUTTON", NULL);
    put("clsrich: end\r\n");
    ExitProcess(42);
}
