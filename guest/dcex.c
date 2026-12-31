/*
 * GetDCEx のシナリオ: 子のある見せた窓と、隠れた窓で、旗と領域ごとに DC を得て、描ける範囲 (GetClipBox)、WindowFromDC、
 * 返し方、最後のエラーを書く。座標は DC の座標で、窓の置き場所に依らない。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

typedef void *HRGN;
IMPORT HDC WINAPI GetDCEx(HWND hwnd, HRGN region, DWORD flags);
IMPORT HWND WINAPI WindowFromDC(HDC dc);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *rect);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT int WINAPI GetSystemMetrics(int index);

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void clip(HDC dc) {
    RECT box;
    line("kind", (DWORD)GetClipBox(dc, &box));
    line("left", (DWORD)box.left);
    line("top", (DWORD)box.top);
    line("right", (DWORD)box.right);
    line("bottom", (DWORD)box.bottom);
}

static void flagged(const char *name, HWND window, DWORD flags) {
    HDC dc;
    SetLastError(1234);
    dc = GetDCEx(window, NULL, flags);
    put(name);
    put(": ");
    line("dc", dc != NULL);
    line("error", GetLastError());
    if (dc != NULL) {
        line("window", WindowFromDC(dc) == window);
        clip(dc);
        line("release", (DWORD)ReleaseDC(window, dc));
    }
}

static void regioned(const char *name, HWND window, DWORD flags) {
    HRGN region = CreateRectRgn(10, 12, 70, 60);
    RECT box;
    HDC dc;
    SetLastError(1234);
    dc = GetDCEx(window, region, flags);
    put(name);
    put(": ");
    line("dc", dc != NULL);
    line("error", GetLastError());
    if (dc != NULL) {
        clip(dc);
        line("release", (DWORD)ReleaseDC(window, dc));
    }
    line("region.alive", (DWORD)GetRgnBox(region, &box));
    DeleteObject(region);
}

static void each(const char *name, HWND window) {
    put(name);
    put(":\r\n");
    flagged("zero", window, 0);
    flagged("cache", window, 2);
    flagged("window", window, 1);
    flagged("window.cache", window, 3);
    flagged("children", window, 0xA);
    flagged("siblings", window, 0x12);
    flagged("parentclip", window, 0x22);
    flagged("noreset", window, 6);
    flagged("locked", window, 0x402);
    flagged("validate", window, 0x200002);
    flagged("high", window, 0x10002);
    regioned("intersect", window, 0x82);
    regioned("exclude", window, 0x42);
    regioned("region.plain", window, 2);
    regioned("intersect.window", window, 0x83);
}

void entry(void) {
    WNDCLASSA class;
    HWND top, child, hidden;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    class.style = 0;
    class.proc = proc;
    class.class_extra = 0;
    class.window_extra = 0;
    class.instance = GetModuleHandleA(NULL);
    class.icon = NULL;
    class.cursor = NULL;
    class.background = NULL;
    class.menu_name = NULL;
    class.class_name = "SakeDcEx";
    RegisterClassA(&class);
    top = CreateWindowExA(0, "SakeDcEx", "dcex", 0x10CF0000, 40, 50, 320, 200, NULL, NULL, class.instance, NULL);
    child = CreateWindowExA(0, "SakeDcEx", "child", 0x50000000, 20, 30, 80, 50, top, (HMENU)1, class.instance, NULL);
    hidden = CreateWindowExA(0, "SakeDcEx", "hidden", 0x00CF0000, 40, 50, 320, 200, NULL, NULL, class.instance, NULL);
    each("top", top);
    each("child", child);
    each("hidden", hidden);
    SetLastError(1234);
    line("null.dc", GetDCEx(NULL, NULL, 2) != NULL);
    line("null.error", GetLastError());
    SetLastError(1234);
    line("stray.dc", GetDCEx((HWND)0x7fff1234, NULL, 2) != NULL);
    line("stray.error", GetLastError());
    ExitProcess(42);
}
