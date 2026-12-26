/*
 * CW_USEDEFAULT の重なるウィンドウの位置と大きさの縦断シナリオ (user32 の CreateWindowExA)。位置の省略の答えは他の
 * ウィンドウにもよるので、大きさと、画面と作業領域との差を比べる。
 *
 * - <名前>.size: ウィンドウの幅と高さ。<名前>.gap: 作業領域の右下とウィンドウの右下の差。
 * - <名前>.at: 位置を渡したウィンドウの左上。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out, UINT flags);

#define CW_USEDEFAULT ((int)0x80000000)
#define CLASS_NAME "SakeCwDefault"
#define SPI_GETWORKAREA 0x30

static void value(const char *name, const char *what, int first, int second) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex((DWORD)first);
    put(",");
    put_hex((DWORD)second);
    put("\r\n");
}

static void create(const char *name, DWORD style, int x, int y, int cx, int cy, HINSTANCE instance) {
    RECT rect, work;
    HWND hwnd = CreateWindowExA(0, CLASS_NAME, "default", style, x, y, cx, cy, NULL, NULL, instance, NULL);
    put(name);
    put(".made=");
    put_hex(hwnd != NULL);
    put("\r\n");
    if (hwnd == NULL)
        return;
    GetWindowRect(hwnd, &rect);
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
    value(name, "size", rect.right - rect.left, rect.bottom - rect.top);
    value(name, "gap", work.right - rect.right, work.bottom - rect.bottom);
    if (x != CW_USEDEFAULT)
        value(name, "at", rect.left, rect.top);
    DestroyWindow(hwnd);
}

static void cascade(const char *name, int left, int top, int right, int bottom, HINSTANCE instance) {
    RECT set, rect, first;
    int i, low_x = 100000, low_y = 100000, high_x = -100000, high_y = -100000, width = 0, height = 0;
    set.left = left;
    set.top = top;
    set.right = right;
    set.bottom = bottom;
    value(name, "set", SystemParametersInfoA(0x2F, 0, &set, 0), 0);
    for (i = 0; i < 80; i++) {
        HWND hwnd = CreateWindowExA(0, CLASS_NAME, "default", 0x00CF0000u, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, NULL, NULL, instance, NULL);
        GetWindowRect(hwnd, &rect);
        if (rect.left < low_x) low_x = rect.left;
        if (rect.top < low_y) low_y = rect.top;
        if (rect.left > high_x) high_x = rect.left;
        if (rect.top > high_y) high_y = rect.top;
        width = rect.right - rect.left;
        height = rect.bottom - rect.top;
        DestroyWindow(hwnd);
    }
    value(name, "size", width, height);
    value(name, "low", low_x, low_y);
    value(name, "high", high_x, high_y);
    first = rect;
    {
        HWND hwnd = CreateWindowExA(0, CLASS_NAME, "default", 0x00CF0000u, CW_USEDEFAULT, CW_USEDEFAULT, 300, 200, NULL, NULL, instance, NULL);
        GetWindowRect(hwnd, &rect);
        value(name, "next", rect.left - first.left, rect.top - first.top);
        DestroyWindow(hwnd);
    }
}

void entry(void) {
    WNDCLASSA wc;
    RECT work;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cwdefault: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    value("screen", "size", GetSystemMetrics(0), GetSystemMetrics(1));
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
    value("work", "size", work.right - work.left, work.bottom - work.top);
    create("both", 0x00CF0000u, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, instance);
    create("sized", 0x00CF0000u, 10, 20, CW_USEDEFAULT, CW_USEDEFAULT, instance);
    create("moved", 0x00CF0000u, 100, 50, CW_USEDEFAULT, 0, instance);
    create("caption", 0x00C00000u, 10, 20, CW_USEDEFAULT, 0, instance);
    create("tall", 0x00CF0000u, 10, 20, 300, CW_USEDEFAULT, instance);
    create("placed", 0x00CF0000u, CW_USEDEFAULT, 0, 300, 200, instance);
    create("xonly", 0x00CF0000u, 10, CW_USEDEFAULT, 300, 200, instance);
    cascade("whole", 0, 0, work.right, work.bottom, instance);
    cascade("full", 0, 0, 1024, 768, instance);
    cascade("svga", 0, 0, 800, 600, instance);
    cascade("flat", 0, 0, 1000, 500, instance);
    cascade("inset", 100, 50, 900, 650, instance);
    cascade("vga", 0, 0, 640, 480, instance);
    SystemParametersInfoA(0x2F, 0, &work, 0);
    put("cwdefault: exit\r\n");
    ExitProcess(42);
}
