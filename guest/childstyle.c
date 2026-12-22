/*
 * 様式の違うゲストのクラスの子を、隠れた親に作って壊す縦断シナリオ (user32 の CreateWindowExA・DestroyWindow・EnableWindow)。
 * 無効の子 (WS_DISABLED)、透き通る子 (WS_EX_TRANSPARENT)、親に知らせない子 (WS_EX_NOPARENTNOTIFY)、それらの組。
 * 作る間・壊す間に親と子の手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。
 */
#include "winlog.h"

IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);

static HINSTANCE module;

static void child(HWND parent, int slot, const char *name, DWORD ex_style, DWORD style) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(ex_style, "SakeStyled", NULL, style, 10, 20, 30, 40, parent, (HMENU)7, module, NULL);
    call_end(name, window != NULL);
    put_value("  style", (DWORD)GetWindowLongA(window, -16));
    put_value(" ex", (DWORD)GetWindowLongA(window, -20));
    put("\r\n");
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(window, 1));
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(window, 0));
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(window));
}

void entry(void) {
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childstyle: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeStyled";
    RegisterClassA(&wc);
    logging = 1;
    name_next(0, "parent");
    parent = CreateWindowExA(0, "SakeStyled", "", WS_POPUP, 100, 100, 200, 120, NULL, NULL, module, NULL);
    child(parent, 1, "disabled", 0, 0x58000000u);
    child(parent, 2, "disabled_hidden", 0, 0x48000000u);
    child(parent, 3, "clear", 0x20u, 0x50000000u);
    child(parent, 4, "clear_disabled", 0x20u, 0x48000000u);
    child(parent, 5, "quiet", 0x4u, 0x50000000u);
    call_begin("destroy.parent");
    call_end("destroy.parent", (DWORD)DestroyWindow(parent));
    put("childstyle: end\r\n");
    ExitProcess(42);
}
