/*
 * 更新の領域を減らす関数の残り (user32 の ValidateRect・ValidateRgn・InvalidateRect・InvalidateRgn・GetUpdateRgn)。
 *
 * - 逆さの矩形、領域でないハンドル、NULL のウィンドウ。
 * - 消去の印: 更新の領域を空にした後と一部を除いた後の BeginPaint の fErase、GetUpdateRgn の bErase が送る消去。
 * - 子のあるウィンドウ: 親と子のそれぞれの更新の領域。
 * 手続きが受けた WM_PAINT・WM_ERASEBKGND・WM_NCPAINT・WM_SYNCPAINT は got の行に書く。
 */
#include "wintree.h"
#include "paint.h"

IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI ValidateRgn(HWND hwnd, HANDLE region);
IMPORT BOOL WINAPI InvalidateRgn(HWND hwnd, HANDLE region, BOOL erase);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, HANDLE region, BOOL erase);
IMPORT HANDLE WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetRegionData(HANDLE region, DWORD size, void *data);

static HANDLE region;
static HWND win;
static HWND child;
static BOOL erased;
static BOOL silent;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static LRESULT WINAPI heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!silent && (msg == 0x0F || msg == 0x14 || msg == 0x85 || msg == 0x88)) {
        put(hwnd == child ? "  got child " : "  got win ");
        put_hex(msg);
        put("\r\n");
    }
    if (msg == 0x14) {
        return erased;
    }
    if (msg == 0x0F) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        if (!silent) {
            put("  erase=");
            put_hex((DWORD)paint.erase);
            put("\r\n");
        }
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pieces(const char *name, HWND hwnd, BOOL erase) {
    DWORD data[8 + 4 * 16];
    DWORD count;
    DWORD i;
    SetLastError(MARK);
    answer(name, (DWORD)GetUpdateRgn(hwnd, region, erase));
    count = GetRegionData(region, sizeof data, data);
    put("  pieces");
    for (i = 8; i < count / 4; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void clean(void) {
    MSG msg;
    silent = 1;
    UpdateWindow(win);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
    ValidateRect(win, NULL);
    silent = 0;
    SetLastError(MARK);
}

void entry(void) {
    static const RECT upside = {60, 50, 20, 20};
    static const RECT middle = {20, 20, 60, 50};
    static const RECT flat = {10, 10, 10, 40};
    int i;
    HANDLE shape;
    plant();
    region = CreateRectRgn(0, 0, 0, 0);
    shape = CreateRectRgn(10, 10, 30, 30);
    put("validatemore: start\r\n");
    silent = 1;
    win = planted(0, WS_POPUP | WS_VISIBLE, 300, 300, 100, 80, NULL);
    SetWindowLongA(win, -4, (LONG)heard);
    for (i = 0; i < 2; i++) {
        erased = i;
        put(i ? "erased\r\n" : "kept\r\n");
        clean();
        answer("upside", (DWORD)InvalidateRect(win, &upside, 0));
        pieces("upside.region", win, 0);
        clean();
        answer("flat", (DWORD)InvalidateRect(win, &flat, 1));
        pieces("flat.region", win, 0);
        clean();
        answer("bad.add", (DWORD)InvalidateRgn(win, (HANDLE)win, 0));
        pieces("bad.region", win, 0);
        clean();
        answer("empty.add", (DWORD)InvalidateRgn(win, CreateRectRgn(0, 0, 0, 0), 1));
        pieces("empty.region", win, 0);
        clean();
        answer("erase.all", (DWORD)InvalidateRect(win, NULL, 1));
        ValidateRect(win, NULL);
        InvalidateRect(win, NULL, 0);
        UpdateWindow(win);
        clean();
        answer("erase.part", (DWORD)InvalidateRgn(win, shape, 1));
        ValidateRect(win, &middle);
        UpdateWindow(win);
        clean();
        InvalidateRect(win, NULL, 1);
        pieces("erase.read", win, 0);
        pieces("erase.send", win, 1);
        pieces("erase.again", win, 1);
        UpdateWindow(win);
        clean();
        pieces("erase.none", win, 1);
        InvalidateRect(win, NULL, 0);
        pieces("erase.unasked", win, 1);
        UpdateWindow(win);
        clean();
        InvalidateRect(win, NULL, 1);
        answer("null.rect", (DWORD)ValidateRect(NULL, &middle));
        pieces("null.region", win, 0);
        answer("null.all", (DWORD)ValidateRect(NULL, NULL));
        pieces("null.region", win, 0);
        UpdateWindow(win);
    }
    child = planted(0, WS_CHILD | WS_VISIBLE, 30, 30, 40, 40, win);
    SetWindowLongA(child, -4, (LONG)heard);
    clean();
    answer("tree.add", (DWORD)InvalidateRect(win, NULL, 0));
    pieces("tree.win", win, 0);
    pieces("tree.child", child, 0);
    answer("tree.cut", (DWORD)ValidateRect(win, NULL));
    pieces("tree.win", win, 0);
    pieces("tree.child", child, 0);
    clean();
    answer("child.add", (DWORD)InvalidateRgn(child, shape, 0));
    pieces("child.win", win, 0);
    pieces("child.child", child, 0);
    answer("child.parent_cut", (DWORD)ValidateRect(win, NULL));
    pieces("child.win", win, 0);
    pieces("child.child", child, 0);
    answer("child.cut", (DWORD)ValidateRgn(child, shape));
    pieces("child.child", child, 0);
    InvalidateRect(child, NULL, 0);
    answer("child.region_cut", (DWORD)ValidateRgn(win, shape));
    pieces("child.child", child, 0);
    put("validatemore: end\r\n");
    ExitProcess(42);
}
