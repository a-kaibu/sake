/*
 * GetSystemMenu(TRUE) (システムメニューを元に戻す) の縦断シナリオ。16bit の Hyperoid は GetSystemMenu(TRUE) が NULL なら
 * GetSystemMenu(FALSE) で項目を足す。
 *
 * ウィンドウの様式ごとに、まだ作っていないメニューを戻す、作って項目を足してから戻す、戻した後にもう一度作る、の答えと
 * 最後のエラー、戻す前のハンドルが残るか、項目の番号と状態を書く。NULL の HWND も調べる。各呼び出しの前に最後のエラーを
 * 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI IsMenu(HMENU menu);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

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

static HMENU ask(const char *name, HWND window, BOOL revert) {
    HMENU menu;
    SetLastError(MARK);
    menu = GetSystemMenu(window, revert);
    value(name, menu != NULL);
    value(" error", GetLastError());
    put("\r\n");
    return menu;
}

static void one(const char *class_name, HINSTANCE module, DWORD style) {
    HWND window;
    HMENU made;
    HMENU again;
    line("style", style);
    /* WS_VISIBLE の様式は、Hyperoid と同じに隠れて作ってから ShowWindow で見せる。 */
    window = CreateWindowExA(0, class_name, "revert", style & ~0x10000000u, 100, 100, 320, 240, NULL, NULL, module, NULL);
    if ((style & 0x10000000u) != 0) {
        ShowWindow(window, 5);
    }
    line("  window", window != NULL);
    ask("  revert.first", window, 1);
    made = ask("  make", window, 0);
    if (made != NULL) {
        line("  append", (DWORD)AppendMenuA(made, 0, 0x100, "added"));
        items(made);
    }
    ask("  revert", window, 1);
    line("  old.is_menu", made != NULL && IsMenu(made));
    again = ask("  again", window, 0);
    line("  same", made == again);
    if (again != NULL) {
        items(again);
    }
    ask("  revert.again", window, 1);
    line("  destroy", (DWORD)DestroyWindow(window));
}

void entry(void) {
    static const DWORD styles[] = {0x02CF0000u, 0x06C80000u, 0x06C00000u, 0x10CF0000u};
    WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysmenurevert: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSysMenuRevert";
    line("class", RegisterClassA(&wc) != 0);
    for (i = 0; i < sizeof styles / sizeof *styles; i++) {
        one(wc.class_name, module, styles[i]);
    }
    ask("null", NULL, 1);
    put("sysmenurevert: exit\r\n");
    ExitProcess(42);
}
