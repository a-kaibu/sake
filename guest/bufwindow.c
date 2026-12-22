/*
 * 描画のバッファ (uxtheme の BeginBufferedPaint) を、見えるウィンドウの DC へ写すゲスト。メモリ DC へ写す側は guest/bufpaint.c。
 *
 * - `window.<形>`: 16x8 のポップアップの DC を写す先にして、四つの形で作り、描き、終える。写した後の画素は GetPixel で読む。
 * - `clear.<形>`・`alpha.<形>`: 上の行から並ばない二つの形の BufferedPaintClear と BufferedPaintSetAlpha。
 * - `mono.<使う色の数>`: CreateDIBSection の 1 ビットの DIB の GetObjectA。
 * - `clipbox.<名前>`: 原点を動かした DC の GetClipBox。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    DWORD size;
    DWORD flags;
    const RECT *exclude;
    const void *blend;
} PAINTPARAMS;
typedef struct {
    BITMAP bitmap;
    BITMAPINFOHEADER header;
    DWORD fields[3];
    HANDLE section;
    DWORD offset;
} DIBSECTION;

IMPORT HANDLE WINAPI BeginBufferedPaint(HDC target, const RECT *rect, int format, const PAINTPARAMS *params, HDC *dc);
IMPORT LONG WINAPI EndBufferedPaint(HANDLE paint, BOOL update);
IMPORT LONG WINAPI BufferedPaintClear(HANDLE paint, const RECT *rect);
IMPORT LONG WINAPI BufferedPaintSetAlpha(HANDLE paint, const RECT *rect, BYTE alpha);

IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u
#define SW_SHOW 5
#define WIDTH 16
#define HEIGHT 8

static const RECT AREA = {3, 2, 13, 6};
static const char *const NAMES[4] = {"compatible", "dib", "topdown", "topdownmono"};

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void newline(void) {
    put("\r\n");
}

static void fill(HDC dc, int l, int t, int r, int b, COLORREF color) {
    RECT area;
    HBRUSH brush = CreateSolidBrush(color);
    area.left = l;
    area.top = t;
    area.right = r;
    area.bottom = b;
    FillRect(dc, &area, brush);
    DeleteObject(brush);
}

static void show(HDC dc) {
    static DWORD pixels[WIDTH * HEIGHT];
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            pixels[y * WIDTH + x] = GetPixel(dc, x, y);
        }
    }
    rows(" target", pixels, WIDTH, WIDTH, HEIGHT);
}

static HANDLE begin(HDC target, int format, const RECT *exclude, HDC *dc) {
    PAINTPARAMS params = {sizeof(PAINTPARAMS), 1u, NULL, NULL};
    HANDLE paint;
    params.exclude = exclude;
    SetLastError(MARK);
    paint = BeginBufferedPaint(target, &AREA, format, &params, dc);
    value("handle", paint != NULL);
    value("error", GetLastError());
    return paint;
}

static void windows(HDC dc) {
    static const RECT INSIDE = {5, 3, 8, 5};
    int i;
    for (i = 0; i < 8; i++) {
        HDC buffer;
        HANDLE paint;
        DWORD answer;
        put(i < 4 ? "window." : "exclude.");
        put(NAMES[i % 4]);
        fill(dc, 0, 0, WIDTH, HEIGHT, RGB(0x40, 0x80, 0xC0));
        paint = begin(dc, i % 4, i < 4 ? NULL : &INSIDE, &buffer);
        if (paint == NULL) {
            newline();
            continue;
        }
        fill(buffer, 4, 3, 7, 5, RGB(0xFF, 0x20, 0x10));
        fill(buffer, 10, 5, 16, 8, RGB(0xFF, 0xFF, 0xFF));
        SetLastError(MARK);
        answer = (DWORD)EndBufferedPaint(paint, TRUE);
        value("end", answer);
        value("error", GetLastError());
        newline();
        show(dc);
    }
}

static void parts(HDC target) {
    static const RECT PART = {4, 3, 8, 5};
    int i;
    for (i = 0; i < 4; i++) {
        HDC buffer;
        HANDLE paint;
        DWORD answer;
        put(i < 2 ? "clear." : "alpha.");
        put(NAMES[i % 2]);
        fill(target, 0, 0, WIDTH, HEIGHT, RGB(0x40, 0x80, 0xC0));
        paint = begin(target, i % 2, NULL, &buffer);
        fill(buffer, 0, 0, 16, 8, RGB(0xFF, 0x20, 0x10));
        SetLastError(MARK);
        answer = (DWORD)(i < 2 ? BufferedPaintClear(paint, &PART) : BufferedPaintSetAlpha(paint, &PART, 0x7F));
        value("answer", answer);
        value("error", GetLastError());
        newline();
        EndBufferedPaint(paint, TRUE);
    }
}

static void monos(void) {
    static const DWORD USED[3] = {0, 1, 2};
    DWORD i;
    for (i = 0; i < 3u; i++) {
        struct {
            BITMAPINFOHEADER header;
            DWORD colors[2];
        } info = {{sizeof(BITMAPINFOHEADER), 40, -3, 1, 1, BI_RGB, 0, 0, 0, 0, 0}, {0, 0xFFFFFFu}};
        DIBSECTION section;
        HBITMAP bitmap;
        LPVOID bits;
        info.header.clr_used = USED[i];
        bitmap = CreateDIBSection(NULL, &info.header, DIB_RGB_COLORS, &bits, NULL, 0);
        put("mono.");
        value("asked", USED[i]);
        value("got", (DWORD)GetObjectA(bitmap, sizeof(section), &section));
        value("used", section.header.clr_used);
        value("important", section.header.clr_important);
        value("image", section.header.size_image);
        value("height", (DWORD)section.header.height);
        newline();
        DeleteObject(bitmap);
    }
}

static void clipbox(const char *name, HDC dc) {
    RECT r = {0x77, 0x77, 0x77, 0x77};
    put("clipbox.");
    put(name);
    value("answer", (DWORD)GetClipBox(dc, &r));
    value("l", (DWORD)r.left);
    value("t", (DWORD)r.top);
    value("r", (DWORD)r.right);
    value("b", (DWORD)r.bottom);
    newline();
}

static void clipboxes(HDC target) {
    clipbox("plain", target);
    SetViewportOrgEx(target, 2, 1, NULL);
    clipbox("viewport", target);
    SetWindowOrgEx(target, 5, 7, NULL);
    clipbox("both", target);
    IntersectClipRect(target, 6, 8, 9, 10);
    clipbox("part", target);
    IntersectClipRect(target, 100, 100, 110, 110);
    clipbox("empty", target);
}

static LRESULT CALLBACK procedure(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

void entry(void) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), WIDTH, -HEIGHT, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    WNDCLASSA wc = {0, procedure, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeBufWindow"};
    HWND window;
    HDC dc;
    LPVOID pixels;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bufwindow: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeBufWindow", "buffer", WS_POPUP, 100, 100, WIDTH, HEIGHT, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOW);
    dc = GetDC(window);
    windows(dc);
    clipbox("window", dc);
    ReleaseDC(window, dc);
    DestroyWindow(window);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, DIB_RGB_COLORS, &pixels, NULL, 0));
    parts(dc);
    monos();
    clipboxes(dc);
    put("bufwindow: end\r\n");
    ExitProcess(42);
}
