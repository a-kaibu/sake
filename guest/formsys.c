/*
 * 大きさを変える枠の無いフォームのシステムメニューの項目 (user32 の GetSystemMenu・EnableMenuItem)。古い体験版 (b502・9ecf の Delphi の
 * フォーム) は、題名の欄・システムメニュー (・最小化のボタン) だけの重なるウィンドウのシステムメニューの最大化を灰色にする。
 *
 * 様式 0x06CA0000・0x06CB0000・0x06C80000 (道具のウィンドウ) の隠れたウィンドウごとに、項目の番号と状態を、灰色にする前と後に書く。
 */
#include "winlog.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define SC_MAXIMIZE 0xF030u
#define MF_GRAYED 1u
#define MF_BYPOSITION 0x0400u

static HINSTANCE module;

static void put_menu(HMENU menu) {
    int count = GetMenuItemCount(menu);
    int i;
    put_value("count", (DWORD)count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put_value("  id", GetMenuItemID(menu, i));
        put_value(" state", GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        put("\r\n");
    }
}

static void one(const char *name, DWORD ex_style, DWORD style) {
    HWND window = CreateWindowExA(ex_style, "SakeFormSys", "FormSys", style, 60, 40, 0x140, 0xF0, NULL, NULL, module, NULL);
    HMENU menu;
    call_begin(name);
    menu = GetSystemMenu(window, FALSE);
    call_end(name, menu != NULL);
    put_menu(menu);
    call_begin("enable");
    call_end("enable", (DWORD)EnableMenuItem(menu, SC_MAXIMIZE, MF_GRAYED));
    put_menu(menu);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formsys: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFormSys";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    one("form", 0, 0x06CA0000u);
    one("maximizable", 0, 0x06CB0000u);
    one("tool", 0x80u, 0x06C80000u);
    put("formsys: end\r\n");
    ExitProcess(42);
}
