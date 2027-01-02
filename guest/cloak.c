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
IMPORT HWND WINAPI WindowFromPoint(POINT point);

static HWND over, under;

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

/* 重なった所の点で当たるのは、上のウィンドウ (1) か下のウィンドウ (2) か他 (0) か。 */
static void hit(const char *name) {
    POINT point = {450, 150};
    HWND found;
    pump();
    found = WindowFromPoint(point);
    line(name, found == over ? 1u : found == under ? 2u : 0u);
    line(" visible", (DWORD)IsWindowVisible(over));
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
