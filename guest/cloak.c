/*
 * DwmSetWindowAttribute の DWMWA_CLOAK で隠したウィンドウの、隠れ方 (持ち物と子も) と画面の点の当たり。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int how);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT long WINAPI DwmSetWindowAttribute(HWND hwnd, DWORD attribute, const void *value, DWORD size);
IMPORT long WINAPI DwmGetWindowAttribute(HWND hwnd, DWORD attribute, void *value, DWORD size);
IMPORT HWND WINAPI WindowFromPoint(POINT point);

static HWND over, owned, child, late, late_child;

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

/* 隠れ方 (DWMWA_CLOAKED)。 */
static void state(const char *name, HWND hwnd) {
    DWORD value = 0xCCCCCCCCu;
    line(name, (DWORD)DwmGetWindowAttribute(hwnd, 14, &value, 4));
    line(" cloaked", value);
}

/* 点で当たるのは、ウィンドウ (1) か子 (4) か他 (0) か。 */
static DWORD at(int x, int y) {
    POINT point = {0, 0};
    HWND found;
    point.x = x;
    point.y = y;
    found = WindowFromPoint(point);
    return found == over ? 1u : found == child ? 4u : 0u;
}

static void look(const char *name) {
    pump();
    line(name, at(450, 150));
    line(" child", at(560, 120));
    line(" visible", (DWORD)IsWindowVisible(over));
    state(" over", over);
    state(" owned", owned);
    state(" child.state", child);
    if (late != NULL) {
        state(" late", late);
        state(" late.child", late_child);
    }
}

static void cloak(DWORD value) {
    line("cloak", value);
    line(" result", (DWORD)DwmSetWindowAttribute(over, 13, &value, 4));
}

void entry(void) {
    WNDCLASSA wc = {0};
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cloak: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "cloak";
    RegisterClassA(&wc);
    over = CreateWindowExA(0x00000008u, "cloak", "over", 0x80000000u, 400, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    ShowWindow(over, 5);
    owned = CreateWindowExA(0, "cloak", "owned", 0x80000000u, 410, 260, 40, 30, over, NULL, wc.instance, NULL);
    child = CreateWindowExA(0, "cloak", "child", 0x50000000u, 150, 10, 30, 30, over, NULL, wc.instance, NULL);
    look("shown");
    cloak(1);
    look("cloaked");
    late = CreateWindowExA(0, "cloak", "late", 0x80000000u, 460, 260, 40, 30, over, NULL, wc.instance, NULL);
    late_child = CreateWindowExA(0, "cloak", "late.child", 0x50000000u, 10, 10, 30, 30, over, NULL, wc.instance, NULL);
    look("late");
    cloak(1);
    look("cloaked.twice");
    cloak(0);
    look("uncloaked");
    cloak(5);
    look("five");
    cloak(0);
    look("five.back");
    put("cloak: end\r\n");
    ExitProcess(42);
}
