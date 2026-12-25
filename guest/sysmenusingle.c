/*
 * 様式ごとのシステムメニューの項目 (user32 の GetSystemMenu) の縦断シナリオ。体験版 b502b06fe9f1 (QLIE、Delphi) の設定のフォームは、題名の欄と
 * システムメニューだけの重なる様式 0x06C80000 で隠れたまま作られ、GetSystemMenu(FALSE) で閉じる項目を調べる。
 *
 * 隠れたウィンドウを作り、GetSystemMenu の答えと最後のエラー、項目の数と各位置の番号と状態、SC_MAXIMIZE・SC_MINIMIZE・SC_SIZE を灰色にする
 * EnableMenuItem の答えを書く。項目の名前は Windows の言語で変わるので書かない。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT DWORD WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);

#define MARK 1234u

static void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

static void items(HMENU menu) {
    int i;
    int count = GetMenuItemCount(menu);
    line("  count", (DWORD)count);
    for (i = 0; i < count; i++) {
        value("  item", (DWORD)i);
        value(" id", GetMenuItemID(menu, i));
        value(" state", GetMenuState(menu, (UINT)i, 0x400u));
        put("\r\n");
    }
}

static void one(const char *class_name, HINSTANCE module, DWORD style) {
    static const UINT commands[] = {0xF030u, 0xF020u, 0xF000u, 0xF060u};
    HWND window;
    HMENU menu;
    unsigned i;
    line("style", style);
    window = CreateWindowExA(0, class_name, "single", style, 100, 100, 320, 240, NULL, NULL, module, NULL);
    line("  window", window != NULL);
    SetLastError(MARK);
    menu = GetSystemMenu(window, 0);
    value("  menu", menu != NULL);
    value(" error", GetLastError());
    put("\r\n");
    if (menu != NULL) {
        items(menu);
        for (i = 0; i < 4; i++) {
            SetLastError(MARK);
            value("  gray", commands[i]);
            value(" was", EnableMenuItem(menu, commands[i], 1));
            value(" error", GetLastError());
            put("\r\n");
        }
        items(menu);
    }
    line("  destroy", (DWORD)DestroyWindow(window));
}

void entry(void) {
    static const DWORD styles[] = {0x06C80000u, 0x04C80000u, 0x06CA0000u, 0x06C90000u, 0x06CC0000u, 0x86CA0000u, 0x06C00000u, 0x02CF0000u};
    WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysmenusingle: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSysMenuSingle";
    line("class", RegisterClassA(&wc) != 0);
    for (i = 0; i < sizeof styles / sizeof *styles; i++) {
        one(wc.class_name, module, styles[i]);
    }
    put("sysmenusingle: exit\r\n");
    ExitProcess(42);
}
