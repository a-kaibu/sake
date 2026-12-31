/*
 * 見せていないウィンドウと見せたウィンドウの GetWindowPlacement を問うゲスト (7-Zip File Manager は見せる前に問う)。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT length;
    UINT flags;
    UINT show;
    POINT least;
    POINT most;
    RECT normal;
} PLACEMENT;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetWindowPlacement(HWND hwnd, PLACEMENT *placement);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void placed(const char *name, HWND window) {
    PLACEMENT placement;
    placement.length = sizeof placement;
    put(name);
    put_value(" answer", (DWORD)GetWindowPlacement(window, &placement));
    put_value(" flags", placement.flags);
    put_value(" show", placement.show);
    put_value(" least", (DWORD)placement.least.x);
    put_value(" ", (DWORD)placement.least.y);
    put_value(" most", (DWORD)placement.most.x);
    put_value(" ", (DWORD)placement.most.y);
    put_value(" normal", (DWORD)placement.normal.left);
    put_value(" ", (DWORD)placement.normal.top);
    put_value(" ", (DWORD)placement.normal.right);
    put_value(" ", (DWORD)placement.normal.bottom);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0001u) {
        placed("create", hwnd);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakePlaced"};
    HWND window;
    HWND popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakePlaced", "placed", 0x00CF0000u, 30, 40, 300, 200, NULL, NULL, wc.instance, NULL);
    placed("new", window);
    MoveWindow(window, 50, 60, 320, 240, FALSE);
    placed("moved", window);
    ShowWindow(window, 5);
    placed("shown", window);
    popup = CreateWindowExA(0, "SakePlaced", "popup", 0x80000000u, 11, 12, 100, 90, window, NULL, wc.instance, NULL);
    placed("owned.new", popup);
    ExitProcess(42);
}
