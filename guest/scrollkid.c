/*
 * 子のウィンドウの ScrollWindow と ScrollWindowEx。Win16 の Castle of the Winds は、知らせの文の子 (様式 0x54200000) を ScrollWindow で
 * 上にずらす。子の上に重なる兄弟、親の外に出た子、縦の帯のある子で、答えと画素と描き直しを求められる所を書く。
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
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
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

#define KID_STYLE 0x54000000u

static const RECT PART = {8, 8, 48, 40};
static const RECT CLIP = {16, 0, 40, 48};
static const RECT DIRTY = {4, 4, 20, 12};

static HWND kid(HWND parent, DWORD style, int x, int y, int width, int height) {
    return CreateWindowExA(0, "SakeScrollKid", "", style, x, y, width, height, parent, NULL, GetModuleHandleA(NULL), NULL);
}

typedef enum { ALONE, COVERED, OUTSIDE, BARRED, OVERPARENT, COUNT } Scene;

static const char *const NAMES[COUNT] = {"alone", "covered", "outside", "barred", "clipchildren"};

static void scroll(Scene scene, int dx, int dy, const RECT *part, const RECT *clip, int dirty, UINT flags, int extended) {
    DWORD outer = WS_POPUP | (scene == OVERPARENT ? 0x02000000u : 0u);
    HWND parent = CreateWindowExA(0, "SakeScrollKid", "", outer, 100, 100, WIDTH + 24, HEIGHT + 24, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HWND child = kid(parent, KID_STYLE | (scene == BARRED ? 0x00200000u : 0u), scene == OUTSIDE ? 48 : 8, scene == OUTSIDE ? 40 : 8, WIDTH + (scene == BARRED ? 17 : 0), HEIGHT);
    HWND over = scene == COVERED ? kid(parent, KID_STYLE, 24, 16, 24, 24) : NULL;
    HRGN region = CreateRectRgn(0, 0, 1, 1);
    RECT area = {9, 9, 9, 9};
    int got;
    ShowWindow(parent, 5);
    if (over != NULL) {
        SetWindowPos(over, NULL, 0, 0, 0, 0, 0x0001u | 0x0002u | 0x0010u);
    }
    UpdateWindow(parent);
    pump();
    fill(child);
    if (dirty) {
        InvalidateRect(child, &DIRTY, FALSE);
    }
    put("-- ");
    put(NAMES[scene]);
    put_value(" dx", (DWORD)dx);
    put_value(" dy", (DWORD)dy);
    put_value(" extended", (DWORD)extended);
    put_value(" flags", flags);
    put_value(" dirty", (DWORD)dirty);
    put_value(" part", part != NULL);
    put_value(" clip", clip != NULL);
    put("\r\n");
    listening = 1;
    SetLastError(MARK);
    got = extended ? ScrollWindowEx(child, dx, dy, part, clip, region, &area, flags) : ScrollWindow(child, dx, dy, part, clip);
    put_value("  result", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
    if (extended) {
        put_rect("  area", &area);
        put("\r\n");
        rects("  returned", region);
    }
    pending(child);
    pieces(child);
    pending(parent);
    picture(child);
    pump();
    listening = 0;
    pending(child);
    DeleteObject(region);
    DestroyWindow(parent);
}

void entry(void) {
    WNDCLASSA cls;
    Scene scene;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollkid: start\r\n");
    cls.style = 0;
    cls.proc = proc;
    cls.class_extra = 0;
    cls.window_extra = 0;
    cls.instance = GetModuleHandleA(NULL);
    cls.icon = NULL;
    cls.cursor = NULL;
    cls.background = (HBRUSH)6;
    cls.menu_name = NULL;
    cls.class_name = "SakeScrollKid";
    RegisterClassA(&cls);
    for (scene = ALONE; scene < COUNT; scene++) {
        scroll(scene, 0, -16, NULL, NULL, 0, 0, 0);
        scroll(scene, 8, 8, &PART, &CLIP, 1, 0, 0);
        scroll(scene, 0, -16, NULL, NULL, 0, 0, 1);
        scroll(scene, -8, 16, NULL, NULL, 1, SW_INVALIDATE | SW_ERASE, 1);
    }
    put("scrollkid: end\r\n");
    ExitProcess(42);
}
