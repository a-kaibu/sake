/*
 * メニューの行の項目の灰色 (MF_GRAYED) と選べない (MF_DISABLED) の一方だけの状態を問うゲスト。
 *
 * 同じ名前の項目を四つ並べ、GetMenuState と WM_UAHDRAWMENUITEM の状態の語を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

#define CLASS_NAME "SakeMenuGray"
#define ITEMS 4

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
static int drawn;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x0092u && !drawn) {
        const DWORD *words = (const DWORD *)lparam;
        put_value("draw position", words[15]);
        put_value(" state", words[4]);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

void entry(void) {
    static const UINT FLAGS[ITEMS] = {0, 1, 3, 2};
    HINSTANCE module = GetModuleHandleA(NULL);
    static WNDCLASSA wc;
    HMENU bar;
    HWND window;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menugray: start\r\n");
    wc.proc = proc;
    wc.instance = module;
    wc.background = (HANDLE)16;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    bar = CreateMenu();
    for (i = 0; i < ITEMS; i++) {
        AppendMenuA(bar, FLAGS[i], 100u + (UINT)i, "Gray");
    }
    for (i = 0; i < ITEMS; i++) {
        put_value("state", GetMenuState(bar, (UINT)i, 0x400u));
        put("\r\n");
    }
    window = CreateWindowExA(8, CLASS_NAME, "Menu", 0x00CF0000u, 40, 40, 420, 200, NULL, bar, module, NULL);
    ShowWindow(window, 10);
    UpdateWindow(window);
    drawn = 1;
    put("menugray: end\r\n");
    ExitProcess(42);
}
