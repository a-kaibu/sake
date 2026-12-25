/*
 * 版 6 のクラスを初めて問う GetClassInfoA の最後のエラーの、前にしたことによる違いを測る縦断シナリオ (user32 の GetClassInfoA)。
 * RICH が 1 なら riched20.dll を読み込む。DO のビット: 1 は RichEdit20A を問う、2 は隠れた RichEdit20A を作る、4 は題名の欄のある隠れた
 * ウィンドウを作る、8 は PeekMessageA、16 はその中に隠れた RichEdit20A の子を作る、32 は隠れたゲストのクラスの子を作る。
 */
#include "out.h"
#include "win.h"
#include "user.h"

#ifndef RICH
#define RICH 1
#endif
#ifndef DO
#define DO 0
#endif

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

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
#if RICH
    put_value("load.riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put("\r\n");
#endif
#if DO & 1
    ask("RichEdit20A", NULL);
#endif
#if DO & 2
    put_value("made", CreateWindowExA(0, "RichEdit20A", "", 0x80000000u, 0, 0, 100, 100, NULL, NULL, module, NULL) != NULL);
    put("\r\n");
#endif
#if DO & 4
    {
        WNDCLASSA wc;
        HWND form;
        wc.style = 0;
        wc.proc = DefWindowProcA;
        wc.class_extra = 0;
        wc.window_extra = 0;
        wc.instance = module;
        wc.icon = NULL;
        wc.cursor = NULL;
        wc.background = NULL;
        wc.menu_name = NULL;
        wc.class_name = "SakeForm";
        RegisterClassA(&wc);
        form = CreateWindowExA(0, "SakeForm", "", 0x06CA0000u, 214, 174, 596, 371, NULL, NULL, module, NULL);
        put_value("form", form != NULL);
        put("\r\n");
#if DO & 8
        {
            MSG msg;
            put_value("peek", PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE));
            put("\r\n");
        }
#endif
#if DO & 16
        put_value("rich.child", CreateWindowExA(0, "RichEdit20A", "", 0x44000000u, 0, 0, 100, 100, form, NULL, module, NULL) != NULL);
        put("\r\n");
#endif
#if DO & 32
        put_value("child", CreateWindowExA(0, "SakeForm", "", 0x44000000u, 0, 0, 100, 100, form, NULL, module, NULL) != NULL);
        put("\r\n");
#endif
    }
#endif
    ask("STATIC", NULL);
    ask("STATIC", module);
    ask("LISTBOX", NULL);
    ask("LISTBOX", NULL);
#if RICH
    ask("RichEdit20A", module);
#endif
    ask("BUTTON", NULL);
    put("clsrich: end\r\n");
    ExitProcess(42);
}
