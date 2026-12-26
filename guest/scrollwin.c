/*
 * 見えるウィンドウの中身を動かす ScrollWindow と ScrollWindowEx の答えと、動いた後の画素と、描き直しを求められる所と、届くメッセージ。
 */
#include "out.h"
#include "user.h"
#include "paint.h"
#include "winlog.h"

IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *box);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD size, void *data);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, HRGN region, BOOL erase);

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI ScrollWindow(HWND hwnd, int dx, int dy, const RECT *scroll, const RECT *clip);
IMPORT int WINAPI ScrollWindowEx(HWND hwnd, int dx, int dy, const RECT *scroll, const RECT *clip, HRGN update, RECT *area, UINT flags);
IMPORT int WINAPI FillRect(HDC dc, const RECT *rect, HBRUSH brush);

#define SW_INVALIDATE 0x2u
#define SW_ERASE 0x4u
#define WIDTH 64
#define HEIGHT 48

static int listening;

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (listening && (msg == 0x000F || msg == 0x0014 || msg == 0x0085)) {
        put("  message=");
        put_hex(msg);
        put("\r\n");
    }
    if (msg == 0x000F) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        if (listening) {
            put_rect("  painted", &paint.paint);
            put_value(" erase", (DWORD)paint.erase);
            put("\r\n");
        }
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 8x8 の升ごとに違う色で塗る */
static void fill(HWND hwnd) {
    HDC dc = GetDC(hwnd);
    int col, row;
    for (row = 0; row < HEIGHT / 8; row++) {
        for (col = 0; col < WIDTH / 8; col++) {
            RECT cell;
            HBRUSH brush = CreateSolidBrush((DWORD)(col * 30) | ((DWORD)(row * 40) << 8) | 0x800000u);
            cell.left = col * 8;
            cell.top = row * 8;
            cell.right = cell.left + 8;
            cell.bottom = cell.top + 8;
            FillRect(dc, &cell, brush);
            DeleteObject(brush);
        }
    }
    ReleaseDC(hwnd, dc);
}

/* 4 画素ごとの点の色を、塗った升の列と行の 2 文字で書く (塗った色でなければ ..) */
static void picture(HWND hwnd) {
    HDC dc = GetDC(hwnd);
    int x, y;
    for (y = 2; y < HEIGHT; y += 4) {
        put("  ");
        for (x = 2; x < WIDTH; x += 4) {
            DWORD color = GetPixel(dc, x, y);
            DWORD red = color & 0xFF, green = (color >> 8) & 0xFF;
            char text[3];
            if ((color >> 16) == 0x80 && red % 30 == 0 && green % 40 == 0) {
                text[0] = (char)('0' + red / 30);
                text[1] = (char)('0' + green / 40);
            } else {
                text[0] = '.';
                text[1] = '.';
            }
            text[2] = 0;
            put(text);
        }
        put("\r\n");
    }
    ReleaseDC(hwnd, dc);
}

/* 領域の長方形を一つずつ書く */
static void rects(const char *name, HRGN region) {
    static DWORD data[8 + 4 * 64];
    DWORD got = GetRegionData(region, sizeof data, data), i;
    put(name);
    if (got != 0) {
        for (i = 0; i < data[2]; i++) {
            put_rect("", (const RECT *)(data + 8 + 4 * i));
        }
    }
    put("\r\n");
}

static void pieces(HWND hwnd) {
    HRGN region = CreateRectRgn(0, 0, 0, 0);
    put_value("  updating", (DWORD)GetUpdateRgn(hwnd, region, FALSE));
    rects("", region);
    DeleteObject(region);
}

static void pending(HWND hwnd) {
    RECT rect = {9, 9, 9, 9};
    BOOL got = GetUpdateRect(hwnd, &rect, FALSE);
    put_value("  update", (DWORD)got);
    put_rect("", &rect);
    put("\r\n");
}

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static HWND made(void) {
    HWND hwnd = CreateWindowExA(0, "SakeScrollWin", "", WS_POPUP, 100, 100, WIDTH, HEIGHT, NULL, NULL, GetModuleHandleA(NULL), NULL);
    return hwnd;
}

static HWND shown(void) {
    HWND hwnd = made();
    ShowWindow(hwnd, 5);
    UpdateWindow(hwnd);
    pump();
    fill(hwnd);
    return hwnd;
}

static const RECT PART = {8, 8, 48, 40};
static const RECT CLIP = {16, 0, 40, 48};
static const RECT DIRTY = {4, 4, 20, 12};
static const RECT WHOLE = {0, 0, WIDTH, HEIGHT};

static void scroll(const char *name, int dx, int dy, const RECT *part, const RECT *clip, int dirty) {
    HWND hwnd = shown();
    BOOL got;
    put("-- ");
    put(name);
    put("\r\n");
    if (dirty) {
        InvalidateRect(hwnd, &DIRTY, FALSE);
    }
    listening = 1;
    SetLastError(MARK);
    got = ScrollWindow(hwnd, dx, dy, part, clip);
    put_value("  result", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
    pending(hwnd);
    pieces(hwnd);
    picture(hwnd);
    pump();
    listening = 0;
    pending(hwnd);
    DestroyWindow(hwnd);
}

static void scroll_ex(const char *name, int dx, int dy, const RECT *part, const RECT *clip, UINT flags, int dirty) {
    HWND hwnd = shown();
    HRGN region = CreateRectRgn(0, 0, 1, 1);
    RECT area = {9, 9, 9, 9}, box = {9, 9, 9, 9};
    int got, kind;
    put("-- ex ");
    put(name);
    put("\r\n");
    if (dirty) {
        InvalidateRect(hwnd, &DIRTY, FALSE);
    }
    listening = 1;
    SetLastError(MARK);
    got = ScrollWindowEx(hwnd, dx, dy, part, clip, region, &area, flags);
    put_value("  result", (DWORD)got);
    put_value(" error", GetLastError());
    put_rect(" area", &area);
    kind = GetRgnBox(region, &box);
    put_value(" region", (DWORD)kind);
    put_rect("", &box);
    put("\r\n");
    rects("  returned", region);
    pending(hwnd);
    pieces(hwnd);
    picture(hwnd);
    pump();
    listening = 0;
    pending(hwnd);
    DeleteObject(region);
    DestroyWindow(hwnd);
}

static void script(void) {
    scroll("right", 12, 0, NULL, NULL, 0);
    scroll("left and down", -12, 8, NULL, NULL, 0);
    scroll("nothing", 0, 0, NULL, NULL, 0);
    scroll("wider than the window", 100, 0, NULL, NULL, 0);
    scroll("part", 8, 4, &PART, NULL, 0);
    scroll("clip", 8, 4, NULL, &CLIP, 0);
    scroll("part and clip", -8, -4, &PART, &CLIP, 0);
    scroll("with a dirty rectangle", 12, 8, NULL, NULL, 1);
    scroll("part with a dirty rectangle", 12, 8, &PART, NULL, 1);
    scroll("part with a whole clip", 8, 4, &PART, &WHOLE, 0);
    scroll("left and down with a dirty rectangle", -12, -8, NULL, NULL, 1);
    scroll_ex("part", 8, 4, &PART, NULL, SW_INVALIDATE, 0);
    scroll_ex("part with a whole clip", -8, -4, &PART, &WHOLE, SW_INVALIDATE, 0);
    scroll_ex("part with a dirty rectangle", 12, 8, &PART, NULL, SW_INVALIDATE, 1);
    scroll_ex("nothing with a dirty rectangle", 0, 0, NULL, NULL, SW_INVALIDATE, 1);
    scroll_ex("plain", 12, 8, NULL, NULL, 0, 0);
    scroll_ex("invalidate", 12, 8, NULL, NULL, SW_INVALIDATE, 0);
    scroll_ex("invalidate and erase", -12, 0, NULL, NULL, SW_INVALIDATE | SW_ERASE, 0);
    scroll_ex("erase only", 0, 8, NULL, NULL, SW_ERASE, 0);
    scroll_ex("part and clip", 8, 4, &PART, &CLIP, SW_INVALIDATE, 0);
    scroll_ex("nothing", 0, 0, NULL, NULL, SW_INVALIDATE, 0);
    scroll_ex("wider than the window", 100, 0, NULL, NULL, SW_INVALIDATE, 0);
    scroll_ex("with a dirty rectangle", 12, 8, NULL, NULL, 0, 1);
    scroll_ex("invalidate with a dirty rectangle", 12, 8, NULL, NULL, SW_INVALIDATE, 1);
}

void entry(void) {
    WNDCLASSA wc;
    HWND hwnd;
    RECT area = {9, 9, 9, 9};
    BOOL got;
    int kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeScrollWin";
    RegisterClassA(&wc);
    script();
    put("-- hidden\r\n");
    hwnd = made();
    SetLastError(MARK);
    got = ScrollWindow(hwnd, 8, 8, NULL, NULL);
    put_value("  result", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
    pending(hwnd);
    {
        HRGN region = CreateRectRgn(0, 0, 1, 1);
        RECT box = {9, 9, 9, 9};
        kind = ScrollWindowEx(hwnd, 8, 8, NULL, NULL, region, &area, SW_INVALIDATE);
        put_value("  result", (DWORD)kind);
        put_rect(" area", &area);
        put_value(" region", (DWORD)GetRgnBox(region, &box));
        put_rect("", &box);
        put("\r\n");
        pending(hwnd);
        DeleteObject(region);
    }
    put("-- no window\r\n");
    SetLastError(MARK);
    got = ScrollWindow((HWND)0x1234, 8, 8, NULL, NULL);
    put_value("  result", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    kind = ScrollWindowEx((HWND)0x1234, 8, 8, NULL, NULL, NULL, NULL, 0);
    put_value("  result", (DWORD)kind);
    put_value(" error", GetLastError());
    put("\r\n");
    ExitProcess(42);
}
