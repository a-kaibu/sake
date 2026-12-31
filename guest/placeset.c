/*
 * 隠れたウィンドウへの SetWindowPlacement を問うゲスト (7-Zip File Manager は見せる前に、問うた置き場と SW_SHOWNORMAL を置く)。
 *
 * 届くメッセージを全て書き (guest/winlog.h)、呼んだ後の GetWindowPlacement とウィンドウの長方形を書く。
 */
#include "winlog.h"

typedef struct {
    UINT length;
    UINT flags;
    UINT show;
    POINT least;
    POINT most;
    RECT normal;
} PLACEMENT;

IMPORT BOOL WINAPI GetWindowPlacement(HWND hwnd, PLACEMENT *placement);
IMPORT BOOL WINAPI SetWindowPlacement(HWND hwnd, const PLACEMENT *placement);

static HWND win;

/* 他のプロセスが置き場の変わったウィンドウにアイコンを問う (WM_GETICON) のと、前面を取れるかで引数の変わる WM_NCACTIVATE は
 * 書かない。 */
static LRESULT CALLBACK placed_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_GETICON || msg == WM_NCACTIVATE) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void now(const char *name) {
    PLACEMENT placement;
    RECT rect;
    logging = 0;
    placement.length = sizeof placement;
    put(name);
    put_value(" answer", (DWORD)GetWindowPlacement(win, &placement));
    put_value(" show", placement.show);
    put_value(" flags", placement.flags);
    put_rect(" normal", &placement.normal);
    GetWindowRect(win, &rect);
    put_rect(" window", &rect);
    put_value(" visible", (DWORD)IsWindowVisible(win));
    put("\r\n");
    logging = 1;
}

static void set(const char *name, UINT length, UINT show, int left, int top, int right, int bottom) {
    PLACEMENT placement;
    logging = 0;
    placement.length = sizeof placement;
    GetWindowPlacement(win, &placement);
    logging = 1;
    placement.length = length;
    placement.show = show;
    placement.normal.left = left;
    placement.normal.top = top;
    placement.normal.right = right;
    placement.normal.bottom = bottom;
    SetLastError(MARK);
    call_begin(name);
    call_end(name, (DWORD)SetWindowPlacement(win, &placement));
    now("after");
}

void entry(void) {
    WNDCLASSA wc = {0, placed_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakePlaceSet"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "SakePlaceSet", "placeset", 0x00CF0000u, 30, 40, 300, 200, NULL, NULL, wc.instance, NULL);
    watch(0, win, "win");
    logging = 1;
    set("same", 44, 0, 30, 40, 330, 240);
    set("moved", 44, 0, 50, 60, 450, 360);
    set("resized", 44, 0, 50, 60, 460, 380);
    set("small", 44, 0, 50, 60, 51, 61);
    set("short", 40, 0, 30, 40, 330, 240);
    watched_by_others = 1;
    on_screen = 1;
    set("normal", 44, 1, 50, 60, 186, 99);
    logging = 0;
    DestroyWindow(win);
    win = CreateWindowExA(0, "SakePlaceSet", "placeset", 0x00CF0000u, 30, 40, 300, 200, NULL, NULL, wc.instance, NULL);
    watch(0, win, "win");
    logging = 1;
    set("normal.moved", 44, 1, 50, 60, 450, 360);
    ExitProcess(42);
}
