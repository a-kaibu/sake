/*
 * Common-Controls 6 の manifest (guest/clsinit.rc) を持ち、InitCommonControls を呼んだプロセスの GetClassInfoA。体験版 c02c の
 * Inno Setup の子 trial.tmp は、始めに InitCommonControls を呼び、無いクラスを何度も問うてから、LISTBOX・BUTTON・STATIC を問う。
 * guest/stdctl.c は InitCommonControls を呼ばないプロセスの同じ答え。
 */
#include "out.h"
#include "win.h"
#include "user.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT void WINAPI InitCommonControls(void);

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
    static const char *const names[] = {"SakeNone", "STATIC", "STATIC", "SakeNone", "LISTBOX", "EDIT", "BUTTON", "COMBOBOX", "SCROLLBAR", "BUTTON"};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clsinit: start\r\n");
    module = GetModuleHandleA(NULL);
    InitCommonControls();
    for (i = 0; i < (int)(sizeof names / sizeof names[0]); i++) {
        ask(names[i], module);
        ask(names[i], NULL);
    }
    put("clsinit: end\r\n");
    ExitProcess(42);
}
