/*
 * DwmSetWindowAttribute の DWMWA_CLOAK で隠したウィンドウの、見え方の問い合わせと画面の点の当たり。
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

static HWND over, under, owned, child;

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

static DWORD at(int x, int y) {
    POINT point = {0, 0};
    HWND found;
    point.x = x;
    point.y = y;
    found = WindowFromPoint(point);
    return found == over ? 1u : found == under ? 2u : found == owned ? 3u : found == child ? 4u : 0u;
}

/* 重なった所の点で当たるのは、上のウィンドウ (1) か下のウィンドウ (2) か他 (0) か。 */
static void hit(const char *name) {
    pump();
    line(name, at(450, 150));
    line(" owned", at(420, 220));
    line(" child", at(560, 120));
    line(" visible", (DWORD)IsWindowVisible(over));
    state(" over", over);
    state(" owned.state", owned);
    state(" child.state", child);
}

static void cloak(DWORD value) {
    line("cloak", value);
    line(" result", (DWORD)DwmSetWindowAttribute(over, 13, &value, 4));
}

static HWND make(const char *title) {
    HWND hwnd = CreateWindowExA(0x00000008u, "cloak", title, 0x80000000u, 400, 100, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(hwnd, 5);
    pump();
    return hwnd;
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
    under = make("under");
    over = make("over");
    owned = CreateWindowExA(0x00000008u, "cloak", "owned", 0x80000000u, 410, 210, 40, 30, over, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(owned, 5);
    child = CreateWindowExA(0, "cloak", "child", 0x50000000u, 150, 10, 30, 30, over, NULL, GetModuleHandleA(NULL), NULL);
    pump();
    hit("shown");
    cloak(1);
    hit("cloaked");
    cloak(1);
    hit("cloaked.twice");
    cloak(0);
    hit("uncloaked");
    cloak(5);
    hit("five");
    cloak(0);
    hit("five.back");
    put("cloak: end\r\n");
    ExitProcess(42);
}
