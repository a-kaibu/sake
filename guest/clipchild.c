/*
 * 見える子のあるウィンドウの更新の領域を、消去を求めて足すか、子の一部だけにかけて足す (user32 の InvalidateRect・ValidateRect・GetUpdateRgn)。
 * 16 ビットの SkiFree は、F2 のやり直しで、子の無い所だけに描く (WS_CLIPCHILDREN の) 主のウィンドウの全体を、消去を求めて無効にする。
 *
 * WS_CLIPCHILDREN の有るものと無いものの順に、親と子のそれぞれの更新の領域と、その後の描き直しで届く WM_PAINT・WM_ERASEBKGND・WM_NCPAINT・
 * WM_SYNCPAINT と fErase を書く。
 */
#include "wintree.h"
#include "paint.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, HANDLE region, BOOL erase);
IMPORT HANDLE WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetRegionData(HANDLE region, DWORD size, void *data);

#define WS_CLIPCHILDREN 0x02000000u

static HANDLE region;
static HWND win;
static HWND child;
static HWND inner;
static BOOL silent;

static LRESULT WINAPI heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!silent && (msg == 0x0F || msg == 0x14 || msg == 0x85 || msg == 0x88)) {
        put(hwnd == inner ? "  got inner " : hwnd == child ? "  got child " : "  got win ");
        put_hex(msg);
        put("\r\n");
    }
    if (msg == 0x14) {
        return 1;
    }
    if (msg == 0x0F) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        if (!silent) {
            put("  erase=");
            put_hex((DWORD)paint.erase);
            put(" rect ");
            put_hex((DWORD)paint.paint.left);
            put(" ");
            put_hex((DWORD)paint.paint.top);
            put(" ");
            put_hex((DWORD)paint.paint.right);
            put(" ");
            put_hex((DWORD)paint.paint.bottom);
            put("\r\n");
        }
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pieces(const char *name, HWND hwnd) {
    DWORD data[8 + 4 * 16];
    DWORD count;
    DWORD i;
    int kind = GetUpdateRgn(hwnd, region, 0);
    put(name);
    put("=");
    put_hex((DWORD)kind);
    count = GetRegionData(region, sizeof data, data);
    for (i = 8; i < count / 4; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void drained(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

/* 更新の領域を空にしてから、rect を無効にして、両方の更新の領域と、描き直しで届くものを書く。 */
static void added(const char *name, const RECT *rect, BOOL erase) {
    silent = 1;
    drained();
    ValidateRect(win, NULL);
    ValidateRect(child, NULL);
    silent = 0;
    SetLastError(1234);
    put(name);
    put(" ");
    put_hex((DWORD)InvalidateRect(win, rect, erase));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    pieces("  win", win);
    pieces("  child", child);
    put(" update\r\n");
    UpdateWindow(win);
    pieces("  win", win);
    pieces("  child", child);
    put(" drain\r\n");
    drained();
}

/* 子の中に (clips なら、子の子の無い所だけに描く子の中に) 子を作り、親の全体を無効にして、三つの更新の領域と描き直しで届くものを書く。 */
static void deep(const char *name, DWORD clips) {
    silent = 1;
    DestroyWindow(child);
    child = planted(0, WS_CHILD | clips, 30, 30, 40, 40, win);
    SetWindowLongA(child, -4, (LONG)heard);
    inner = planted(0, WS_CHILD | WS_VISIBLE, 5, 5, 10, 10, child);
    SetWindowLongA(inner, -4, (LONG)heard);
    ShowWindow(child, 5);
    drained();
    InvalidateRect(win, NULL, 0);
    silent = 0;
    put(name);
    put("\r\n");
    pieces("  win", win);
    pieces("  child", child);
    pieces("  inner", inner);
    drained();
    InvalidateRect(win, NULL, 0);
    InvalidateRect(child, NULL, 0);
    ValidateRect(win, NULL);
    pieces("  cut.child", child);
    pieces("  cut.inner", inner);
    drained();
}

/* 親と一緒に描き直しを求められた子が、親から除かれて空になった後、自分だけ消去を求めずに無効になったときに届くものを書く。 */
static void again(void) {
    put("again\r\n");
    InvalidateRect(win, NULL, 0);
    ValidateRect(win, NULL);
    pieces("  child", child);
    InvalidateRect(child, NULL, 0);
    drained();
}

/* 両方を無効にした後で、rect を親から除く。 */
static void cut(const char *name, const RECT *rect) {
    silent = 1;
    drained();
    InvalidateRect(win, NULL, 1);
    InvalidateRect(child, NULL, 1);
    silent = 0;
    put(name);
    put(" ");
    put_hex((DWORD)ValidateRect(win, rect));
    put("\r\n");
    pieces("  win", win);
    pieces("  child", child);
    drained();
}

void entry(void) {
    static const RECT part = {10, 10, 50, 50};
    static const RECT inside = {40, 40, 50, 50};
    static const RECT cover = {20, 20, 75, 75};
    static const RECT aside = {0, 0, 20, 20};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    region = CreateRectRgn(0, 0, 0, 0);
    put("clipchild: start\r\n");
    for (i = 0; i < 2; i++) {
        put(i ? "plain\r\n" : "clipping\r\n");
        silent = 1;
        win = planted(0, WS_POPUP | (i ? 0 : WS_CLIPCHILDREN), 300, 300, 100, 80, NULL);
        ShowWindow(win, 5);
        SetWindowLongA(win, -4, (LONG)heard);
        child = planted(0, WS_CHILD | WS_VISIBLE, 30, 30, 40, 40, win);
        SetWindowLongA(child, -4, (LONG)heard);
        drained();
        added("all", NULL, 0);
        added("all.erase", NULL, 1);
        added("part", &part, 0);
        added("part.erase", &part, 1);
        added("inside", &inside, 0);
        added("inside.erase", &inside, 1);
        added("cover", &cover, 0);
        added("cover.erase", &cover, 1);
        added("aside.erase", &aside, 1);
        cut("cut.all", NULL);
        cut("cut.part", &part);
        cut("cut.inside", &inside);
        cut("cut.aside", &aside);
        again();
        deep("deep", 0);
        deep("deep.clip", WS_CLIPCHILDREN);
        silent = 1;
        DestroyWindow(win);
        drained();
    }
    put("clipchild: end\r\n");
    ExitProcess(42);
}
