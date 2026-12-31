/*
 * 子のウィンドウの GetWindowPlacement を問うゲスト (7-Zip File Manager は ReBar の子に問う)。
 *
 * 見える親と隠れた親の中の、子と孫の置き場の 11 語と答えと最後のエラーを書く。位置は親のクライアント領域からの座標か画面の座標かが
 * 分かるように、親を画面の (30, 40) に置く。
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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

static void ask(const char *name, HWND hwnd) {
    PLACEMENT placement = {sizeof(PLACEMENT), 0x5555u, 0x5555u, {0x55, 0x55}, {0x55, 0x55}, {0x55, 0x55, 0x55, 0x55}};
    RECT rect;
    SetLastError(MARK);
    put(name);
    put_value(" answer", (DWORD)GetWindowPlacement(hwnd, &placement));
    put_value(" error", GetLastError());
    put_value(" length", placement.length);
    put_value(" flags", placement.flags);
    put_value(" show", placement.show);
    put_four(" least", placement.least.x, placement.least.y, 0, 0);
    put_four(" most", placement.most.x, placement.most.y, 0, 0);
    put_rect(" normal", &placement.normal);
    GetWindowRect(hwnd, &rect);
    put_rect(" window", &rect);
    put("\r\n");
}

/* length の違う構造体で問う。 */
static void sized(const char *name, HWND hwnd, UINT length) {
    PLACEMENT placement = {0, 0x5555u, 0x5555u, {0x55, 0x55}, {0x55, 0x55}, {0x55, 0x55, 0x55, 0x55}};
    placement.length = length;
    SetLastError(MARK);
    put(name);
    put_value(" answer", (DWORD)GetWindowPlacement(hwnd, &placement));
    put_value(" error", GetLastError());
    put_value(" length", placement.length);
    put_value(" show", placement.show);
    put_rect(" normal", &placement.normal);
    put("\r\n");
}

static void scene(const char *name, int shown, HINSTANCE module) {
    HWND win, child, inner, hidden;
    put(name);
    put("\r\n");
    win = CreateWindowExA(0, "SakePlaceChild", "placechild", 0x00CF0000u, 30, 40, 300, 200, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, "SakePlaceChild", "", 0x50800000u, 7, 11, 100, 80, win, (HMENU)1, module, NULL);
    inner = CreateWindowExA(0, "SakePlaceChild", "", 0x50000000u, 5, 3, 40, 30, child, (HMENU)2, module, NULL);
    hidden = CreateWindowExA(0, "SakePlaceChild", "", 0x40000000u, -4, -6, 40, 30, win, (HMENU)3, module, NULL);
    if (shown) {
        ShowWindow(win, 5);
    }
    ask("child", child);
    ask("inner", inner);
    ask("hidden", hidden);
    sized("child.zero", child, 0);
    sized("child.short", child, 40);
    sized("child.long", child, 48);
    sized("child.garbage", child, 0x12345678u);
    sized("top.zero", win, 0);
    sized("top.long", win, 48);
    DestroyWindow(win);
}

void entry(void) {
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakePlaceChild"};
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.instance = module;
    RegisterClassA(&wc);
    scene("unshown", 0, module);
    scene("shown", 1, module);
    ExitProcess(42);
}
