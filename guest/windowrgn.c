/*
 * SetWindowRgn と GetWindowRgn: 戻り値と最後のエラー、届くメッセージ、DC の切り抜き、画面の点のウィンドウ、更新の長方形。
 * 他のアプリに隠れない最も手前 (WS_EX_TOPMOST) のポップアップ front と、その子 child で測る。
 */
#include "winlog.h"
#include "gdi.h"

#ifndef _WIN64
IMPORT HWND WINAPI WindowFromPoint(POINT point);
#endif
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT int WINAPI SetWindowRgn(HWND hwnd, HRGN region, BOOL redraw);
IMPORT int WINAPI GetWindowRgn(HWND hwnd, HRGN region);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT HDC WINAPI GetWindowDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI CombineRgn(HRGN to, HRGN a, HRGN b, int mode);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *rect);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT BOOL WINAPI PtVisible(HDC dc, int x, int y);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

#define POPUP 0x80000000u

static HWND front, child;
static HRGN out_rgn;
static HINSTANCE module;

/* WM_NCPAINT の wParam が領域なら、その外接の矩形も書く。 */
static LRESULT WINAPI region_proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (logging && message == 0x0085u && wparam > 1) {
        RECT rect = {0, 0, 0, 0};
        int kind = GetRgnBox((HRGN)wparam, &rect);
        put_value("ncpaint-region kind", (DWORD)kind);
        put_rect("", &rect);
        put("\r\n");
    }
    return naming_proc(hwnd, message, wparam, lparam);
}

static void boxed(const char *name, int kind, const RECT *rect) {
    put(name);
    put_value(" kind", (DWORD)kind);
    put_rect("", rect);
    put("\r\n");
}

static void window_region(const char *name, HWND hwnd) {
    RECT rect = {0, 0, 0, 0};
    DWORD error;
    int kind;
    SetLastError(MARK);
    kind = GetWindowRgn(hwnd, out_rgn);
    error = GetLastError();
    put(name);
    put_value(" get", (DWORD)kind);
    put_value(" error", error);
    if (kind != 0) {
        GetRgnBox(out_rgn, &rect);
        put_rect("", &rect);
    }
    put("\r\n");
}

static void clips(const char *name, HWND hwnd) {
    RECT rect;
    HDC dc = GetDC(hwnd);
    int kind = GetClipBox(dc, &rect);
    put(name);
    put_value(" client", (DWORD)kind);
    put_rect("", &rect);
    put_value(" pt15", (DWORD)PtVisible(dc, 15, 15));
    put_value(" pt150", (DWORD)PtVisible(dc, 150, 50));
    ReleaseDC(hwnd, dc);
    put("\r\n");
}

/* 枠を含む DC の切り抜き。子を切り抜くウィンドウでは測らない。 */
static void window_clips(const char *name, HWND hwnd) {
    RECT rect;
    HDC dc = GetWindowDC(hwnd);
    int kind = GetClipBox(dc, &rect);
    put(name);
    put_value(" window", (DWORD)kind);
    put_rect("", &rect);
    put_value(" pt15", (DWORD)PtVisible(dc, 15, 15));
    put_value(" pt150", (DWORD)PtVisible(dc, 150, 50));
    ReleaseDC(hwnd, dc);
    put("\r\n");
}

#ifdef _WIN64
/* WindowFromPoint は点を値で受けるので、sake は 32bit の形だけを持つ。 */
static void at(const char *name, int x, int y) {
    (void)name;
    (void)x;
    (void)y;
}
#else
static void at(const char *name, int x, int y) {
    POINT point;
    HWND found;
    point.x = x;
    point.y = y;
    found = WindowFromPoint(point);
    put(name);
    put_window(" window", found);
    put("\r\n");
}
#endif

static void updates(const char *name) {
    RECT rect;
    put(name);
    put_value(" front", (DWORD)GetUpdateRect(front, &rect, FALSE));
    put_rect("", &rect);
    if (child != NULL) {
        put_value(" child", (DWORD)GetUpdateRect(child, &rect, FALSE));
        put_rect("", &rect);
    }
    put("\r\n");
}

static void set(const char *name, HWND hwnd, HRGN region, BOOL redraw) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowRgn(hwnd, region, redraw));
}

static void settle(void) {
    drain();
    if (front != NULL) {
        ValidateRect(front, NULL);
    }
    if (child != NULL) {
        ValidateRect(child, NULL);
    }
}

static HRGN rect_region(int left, int top, int right, int bottom) {
    return CreateRectRgn(left, top, right, bottom);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HRGN two, other, lost;
    HWND gone;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    module = GetModuleHandleA(NULL);
    wc.proc = region_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeRgn";
    RegisterClassA(&wc);
    on_screen = 1;
    hide_errors = 1;
    out_rgn = rect_region(0, 0, 1, 1);

    two = rect_region(5, 5, 50, 40);
    front = CreateWindowExA(8, "SakeRgn", "hidden", POPUP | 0x04000000u, 100, 100, 200, 150, NULL, NULL, module, NULL);
    watch(1, front, "hidden");
    logging = 1;
    set("hidden-set", front, two, TRUE);
    put_value("handle-after-set delete", (DWORD)DeleteObject(two));
    put("\r\n");
    window_region("hidden", front);
    clips("clips-hidden", front);
    updates("after-hidden-set");
    set("hidden-quiet", front, rect_region(10, 10, 60, 50), FALSE);
    /* 見せるときのメッセージは、前面を取れるかで変わるので書かない (guest/showframed)。 */
    logging = 0;
    ShowWindow(front, 1);
    logging = 1;
    window_region("shown", front);
    clips("clips-shown", front);
    window_clips("window-shown", front);
    updates("after-show");
    settle();
    logging = 0;
    DestroyWindow(front);
    front = NULL;
    settle();

    name_next(1, "front");
    front = CreateWindowExA(8, "SakeRgn", "front", POPUP | 0x06000000u, 100, 100, 200, 150, NULL, NULL, module, NULL);
    ShowWindow(front, 1);
    settle();
    logging = 1;

    window_region("before", front);
    gone = CreateWindowExA(0, "SakeRgn", "gone", POPUP, 0, 0, 10, 10, NULL, NULL, module, NULL);
    DestroyWindow(gone);
    lost = rect_region(0, 0, 5, 5);
    set("set-gone", gone, lost, FALSE);
    window_region("get-gone", gone);
    put_value("lost-still", (DWORD)GetRgnBox(lost, &rect));
    put("\r\n");
    set("set-bad-region", front, (HRGN)front, FALSE);
    set("remove-none", front, NULL, FALSE);

    set("set-rect", front, rect_region(10, 10, 100, 80), FALSE);
    window_region("rect", front);
    GetWindowRect(front, &rect);
    boxed("window-rect", 0, &rect);
    GetClientRect(front, &rect);
    boxed("client-rect", 0, &rect);
    clips("clips-rect", front);
    at("inside", 150, 150);
    at("outside", 250, 220);
    updates("after-rect");
    settle();
    InvalidateRect(front, NULL, FALSE);
    updates("invalidated");
    settle();

    set("set-redraw", front, rect_region(20, 20, 120, 90), TRUE);
    updates("after-redraw");
    settle();
    set("set-grow", front, rect_region(0, 0, 150, 100), TRUE);
    updates("after-grow");
    settle();

    two = rect_region(0, 0, 50, 40);
    other = rect_region(100, 60, 180, 140);
    CombineRgn(two, two, other, 2);
    set("set-two", front, two, TRUE);
    window_region("two", front);
    clips("clips-two", front);
    at("in-first", 120, 120);
    at("in-gap", 180, 150);
    settle();

    set("set-large", front, rect_region(-20, -30, 500, 400), TRUE);
    window_region("large", front);
    clips("clips-large", front);
    at("large-outside-window", 320, 260);
    settle();

    set("set-empty", front, rect_region(0, 0, 0, 0), TRUE);
    window_region("empty", front);
    clips("clips-empty", front);
    at("empty-point", 150, 150);
    updates("after-empty");
    settle();

    set("set-null", front, NULL, TRUE);
    window_region("removed", front);
    clips("clips-removed", front);
    updates("after-null");
    settle();

    logging = 0;
    child = CreateWindowExA(0, "SakeRgn", "child", 0x50000000u, 10, 10, 100, 80, front, NULL, module, NULL);
    settle();
    logging = 1;
    watch(2, child, "child");
    set("set-child", child, rect_region(0, 0, 30, 20), TRUE);
    window_region("child-region", child);
    clips("clips-child", child);
    clips("clips-parent", front);
    at("child-inside", 120, 120);
    at("child-outside", 180, 160);
    updates("after-child");
    {
        HDC dc = GetDC(front);
        put_value("front-client pt15", (DWORD)PtVisible(dc, 15, 15));
        put_value(" pt60", (DWORD)PtVisible(dc, 60, 60));
        ReleaseDC(front, dc);
        put("\r\n");
    }
    set("child-same", child, rect_region(0, 0, 30, 20), TRUE);
    updates("after-child-same");
    settle();
    set("child-grow", child, rect_region(0, 0, 60, 40), TRUE);
    updates("after-child-grow");
    settle();
    set("child-quiet", child, rect_region(0, 0, 30, 20), FALSE);
    updates("after-child-quiet");
    settle();
    set("child-null", child, NULL, TRUE);
    updates("after-child-null");
    settle();

    set("child-again", child, rect_region(0, 0, 30, 20), TRUE);
    settle();
    InvalidateRect(child, NULL, FALSE);
    updates("invalidated-child");
    settle();
    InvalidateRect(front, NULL, FALSE);
    updates("invalidated-parent");
    settle();

    put("end\r\n");
    ExitProcess(42);
}
