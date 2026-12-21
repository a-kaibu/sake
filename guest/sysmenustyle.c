/*
 * 様式ごとのシステムメニュー (user32 の GetSystemMenu・GetMenuItemCount・GetMenuItemID・GetMenuState)。題名の欄のある
 * 重なるウィンドウとポップアップを、WS_SYSMENU・WS_THICKFRAME・WS_MINIMIZEBOX・WS_MAXIMIZEBOX の 16 通りの組で隠して作り、
 * GetSystemMenu(FALSE) の答え・最後のエラー (前に 1234 にする)・二度目が同じハンドルかと、項目の番号と状態を書く。
 * 項目の名前は Windows の言語で変わるので書かない。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define WS_CAPTION 0x00C00000u
#define WS_CLIPCHILDREN 0x02000000u
#define MF_BYPOSITION 0x0400u
#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void row(HINSTANCE module, DWORD style) {
    HWND window = CreateWindowExA(0, "SakeSysMenuStyle", "s", style, 0, 0, 0, 0, NULL, NULL, module, NULL);
    HMENU menu;
    int count;
    int i;
    put_value("style", style);
    put_value(" window", window != NULL);
    SetLastError(MARK);
    menu = GetSystemMenu(window, FALSE);
    put_value(" menu", menu != NULL);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" again", GetSystemMenu(window, FALSE) == menu);
    put_value(" error", GetLastError());
    put("\r\n");
    count = menu == NULL ? 0 : GetMenuItemCount(menu);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(GetMenuItemID(menu, i));
        put(":");
        put_hex(GetMenuState(menu, (UINT)i, MF_BYPOSITION));
    }
    put("\r\n");
    DestroyWindow(window);
}

void entry(void) {
    static const DWORD kinds[2] = {WS_CLIPCHILDREN, WS_POPUP};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    DWORD kind;
    DWORD bits;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysmenustyle: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSysMenuStyle";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    for (kind = 0; kind < 2; kind++) {
        /* WS_SYSMENU 0x80000・WS_THICKFRAME 0x40000・WS_MINIMIZEBOX 0x20000・WS_MAXIMIZEBOX 0x10000。 */
        for (bits = 0; bits < 16; bits++) {
            row(module, kinds[kind] | WS_CAPTION | (bits << 16));
        }
    }
    put("sysmenustyle: end\r\n");
    ExitProcess(42);
}
