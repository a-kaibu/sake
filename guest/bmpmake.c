/*
 * ビットマップと模様のブラシを作る残りの関数の縦断シナリオ (gdi32 の CreateBitmapIndirect・CreateDiscardableBitmap・
 * CreateDIBitmap・CreatePatternBrush・CreateDIBPatternBrush・SetPixelV・PolyPolyline)。
 *
 * - 作ったビットマップは GetObjectA の BITMAP と、32 ビットの DIB へ写した画素で確かめる。
 * - 模様のブラシは 8x8 より小さい・大きい、白黒と色のビットマップで、原点を動かして塗った画素で確かめる。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateBitmapIndirect(const void *bitmap);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT HBITMAP WINAPI CreateDiscardableBitmap(HDC dc, int width, int height);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HBITMAP WINAPI CreateDIBitmap(HDC dc, const BITMAPINFOHEADER *header, DWORD init, const void *bits, const void *info, UINT usage);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateDIBPatternBrush(HANDLE packed, UINT usage);
IMPORT HBRUSH WINAPI CreateDIBPatternBrushPt(const void *packed, UINT usage);
IMPORT BOOL WINAPI SetPixelV(HDC dc, int x, int y, COLORREF color);
IMPORT BOOL WINAPI PolyPolyline(HDC dc, const POINT *points, const DWORD *counts, DWORD count);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT HANDLE WINAPI GlobalAlloc(UINT flags, SIZE_T size);
IMPORT LPVOID WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT HANDLE WINAPI GlobalFree(HANDLE memory);

#define SIDE 12
static HDC canvas;
static DWORD *pixels;
static HDC other;
static HDC screen;

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        pixels[i] = 0x00EEEEEEu;
    }
}

static void show(const char *name, int rows) {
    int y;
    GdiFlush();
    put(name);
    put(":\r\n");
    for (y = 0; y < rows; y++) {
        words(" row", pixels + y * SIDE, SIDE);
    }
}

static void made(const char *name, HBITMAP bitmap) {
    DWORD error = GetLastError();
    DWORD at[7];
    HGDIOBJ old;
    put(name);
    put("=");
    put_hex(bitmap != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (bitmap == NULL) {
        return;
    }
    line(" stock", bitmap == (HBITMAP)GetStockObject(21));
    untouched(at, 7);
    ANSWER(" object", GetObjectA(bitmap, 24, at));
    line(" bits.null", at[5] == 0);
    at[5] = 0;
    words(" bitmap", at, 7);
    old = SelectObject(other, bitmap);
    line(" selected", old != NULL);
    if (old != NULL && (LONG)at[1] <= SIDE) {
        clear();
        ANSWER(" copied", BitBlt(canvas, 0, 0, SIDE, 3, other, 0, 0, SRCCOPY));
        show(" pixels", 3);
        SelectObject(other, old);
    }
    ANSWER(" delete", DeleteObject(bitmap));
}

#define MADE(name, call) (SetLastError(MARK), made((name), (call)))

static void brushed(const char *name, HBRUSH brush) {
    DWORD error = GetLastError();
    DWORD at[4];
    HGDIOBJ old;
    put(name);
    put("=");
    put_hex(brush != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (brush == NULL) {
        return;
    }
    ANSWER(" type", GetObjectType(brush));
    untouched(at, 4);
    ANSWER(" object", GetObjectA(brush, 12, at));
    line(" style", at[0]);
    line(" color", at[1]);
    line(" hatch.zero", at[2] == 0);
    old = SelectObject(canvas, brush);
    clear();
    ANSWER(" fill", PatBlt(canvas, 0, 0, SIDE, SIDE, PATCOPY));
    show(" at0", SIDE);
    SetBrushOrgEx(canvas, 3, 2, NULL);
    PatBlt(canvas, 1, 1, SIDE - 2, 4, PATCOPY);
    show(" at3.2", 6);
    SetBrushOrgEx(canvas, 0, 0, NULL);
    SelectObject(canvas, old);
    ANSWER(" delete", DeleteObject(brush));
}

#define BRUSHED(name, call) (SetLastError(MARK), brushed((name), (call)))

static struct {
    BITMAPINFOHEADER header;
    DWORD rest[2 + 64];
} dib;

static void header(int width, int height, WORD bits) {
    BYTE *at = (BYTE *)&dib;
    DWORD i;
    for (i = 0; i < sizeof dib; i++) {
        at[i] = 0;
    }
    dib.header.size = 40;
    dib.header.width = width;
    dib.header.height = height;
    dib.header.planes = 1;
    dib.header.bit_count = bits;
}

static void indirect(void) {
    static const WORD mono[] = {0x0080, 0x0040, 0x00A0, 0x00F0, 0x0010, 0x0008};
    static const DWORD color[] = {0x00112233u, 0xFF445566u, 0x00778899u, 0x00AABBCCu};
    BITMAP bitmap;
    bitmap.type = 0;
    bitmap.width = 5;
    bitmap.height = 3;
    bitmap.width_bytes = 2;
    bitmap.planes = 1;
    bitmap.bits_pixel = 1;
    bitmap.bits = (LPVOID)mono;
    MADE("indirect.mono", CreateBitmapIndirect(&bitmap));
    SetTextColor(canvas, 0x00112233u);
    SetBkColor(canvas, 0x00AABBCCu);
    MADE("indirect.mono.colored", CreateBitmapIndirect(&bitmap));
    SetTextColor(canvas, 0);
    SetBkColor(canvas, 0x00FFFFFFu);
    bitmap.width_bytes = 4;
    MADE("indirect.mono.wide", CreateBitmapIndirect(&bitmap));
    bitmap.width_bytes = 0;
    MADE("indirect.mono.stride0", CreateBitmapIndirect(&bitmap));
    bitmap.width_bytes = 1;
    MADE("indirect.mono.stride1", CreateBitmapIndirect(&bitmap));
    bitmap.width_bytes = 2;
    bitmap.type = 7;
    MADE("indirect.type7", CreateBitmapIndirect(&bitmap));
    bitmap.type = 0;
    bitmap.bits = NULL;
    MADE("indirect.nobits", CreateBitmapIndirect(&bitmap));
    bitmap.width = 0;
    MADE("indirect.width0", CreateBitmapIndirect(&bitmap));
    bitmap.width = 5;
    bitmap.height = 0;
    MADE("indirect.height0", CreateBitmapIndirect(&bitmap));
    bitmap.height = -3;
    MADE("indirect.height.minus", CreateBitmapIndirect(&bitmap));
    bitmap.height = 3;
    bitmap.width = -5;
    MADE("indirect.width.minus", CreateBitmapIndirect(&bitmap));
    bitmap.width = 2;
    bitmap.height = 2;
    bitmap.width_bytes = 8;
    bitmap.bits_pixel = 32;
    bitmap.bits = (LPVOID)color;
    MADE("indirect.color", CreateBitmapIndirect(&bitmap));
    bitmap.bits_pixel = 0;
    MADE("indirect.bits0", CreateBitmapIndirect(&bitmap));
    bitmap.bits_pixel = 1;
    bitmap.planes = 0;
    bitmap.bits = NULL;
    MADE("indirect.planes0", CreateBitmapIndirect(&bitmap));
    MADE("bitmap.width0", CreateBitmap(0, 3, 1, 1, NULL));
    MADE("bitmap.width.minus", CreateBitmap(-5, 3, 1, 1, NULL));
    MADE("bitmap.color", CreateBitmap(2, 2, 1, 32, color));
    MADE("bitmap.color.nobits", CreateBitmap(2, 2, 1, 32, NULL));
    MADE("bitmap.height0", CreateBitmap(3, 0, 1, 32, NULL));
    MADE("bitmap.height.minus", CreateBitmap(5, -3, 1, 1, NULL));
    MADE("bitmap.bits0", CreateBitmap(2, 2, 1, 0, NULL));
    MADE("bitmap.planes0", CreateBitmap(2, 2, 0, 1, NULL));
    MADE("bitmap.zero.minus", CreateBitmap(0, -3, 1, 1, NULL));
    MADE("bitmap.minus.zero", CreateBitmap(-3, 0, 1, 1, NULL));
    MADE("bitmap.planes0.bits32", CreateBitmap(2, 2, 0, 32, color));
    MADE("bitmap.planes0.bits0", CreateBitmap(2, 2, 0, 0, NULL));
    bitmap.width = 20;
    bitmap.height = 2;
    bitmap.planes = 1;
    bitmap.bits_pixel = 1;
    bitmap.width_bytes = 0;
    MADE("indirect.nobits.stride0", CreateBitmapIndirect(&bitmap));
    bitmap.width_bytes = 2;
    MADE("indirect.nobits.narrow", CreateBitmapIndirect(&bitmap));
    bitmap.bits = (LPVOID)mono;
    MADE("indirect.narrow", CreateBitmapIndirect(&bitmap));
    bitmap.width = 0;
    bitmap.width_bytes = 0;
    MADE("indirect.width0.stride0", CreateBitmapIndirect(&bitmap));
    bitmap.planes = 0;
    bitmap.width_bytes = 2;
    MADE("indirect.width0.planes0", CreateBitmapIndirect(&bitmap));
    bitmap.width = 5;
    bitmap.bits_pixel = 32;
    bitmap.width_bytes = 20;
    MADE("indirect.planes0.bits32", CreateBitmapIndirect(&bitmap));
}

static void discardable(void) {
    HDC memory = CreateCompatibleDC(NULL);
    MADE("discard.screen", CreateDiscardableBitmap(screen, 5, 3));
    MADE("discard.memory", CreateDiscardableBitmap(memory, 5, 3));
    MADE("discard.zero", CreateDiscardableBitmap(screen, 0, 3));
    MADE("discard.zeroheight", CreateDiscardableBitmap(screen, 5, 0));
    MADE("discard.minus", CreateDiscardableBitmap(screen, -5, 3));
    MADE("discard.null", CreateDiscardableBitmap(NULL, 5, 3));
    MADE("compatible.zero", CreateCompatibleBitmap(screen, 0, 3));
    MADE("compatible.null", CreateCompatibleBitmap(NULL, 5, 3));
    MADE("compatible.minus", CreateCompatibleBitmap(screen, 5, -3));
    MADE("compatible.zero.minus", CreateCompatibleBitmap(screen, 0, -3));
    MADE("compatible.minus.zero", CreateCompatibleBitmap(screen, -5, 0));
    MADE("compatible.notdc", CreateCompatibleBitmap((HDC)GetStockObject(0), 5, 3));
    {
        HBITMAP bitmap = CreateCompatibleBitmap(screen, 4, 4);
        HGDIOBJ old = SelectObject(memory, bitmap);
        MADE("compatible.ddb", CreateCompatibleBitmap(memory, 5, 3));
        SelectObject(memory, old);
        DeleteObject(bitmap);
        bitmap = CreateBitmap(4, 4, 1, 1, NULL);
        old = SelectObject(memory, bitmap);
        MADE("compatible.mono", CreateCompatibleBitmap(memory, 5, 3));
        SelectObject(memory, old);
        DeleteObject(bitmap);
    }
    DeleteDC(memory);
}

static void dibitmap(void) {
    HDC memory = CreateCompatibleDC(NULL);
    HBITMAP bitmap;
    header(4, 2, 32);
    dib.rest[0] = 0x00112233u;
    dib.rest[1] = 0xFF445566u;
    dib.rest[4] = 0x00FF0000u;
    dib.rest[5] = 0x0000FF00u;
    MADE("dibitmap.noinit", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    MADE("dibitmap.noinit.bits", CreateDIBitmap(screen, &dib.header, 0, dib.rest, &dib, 0));
    MADE("dibitmap.init", CreateDIBitmap(screen, &dib.header, 4, dib.rest, &dib, 0));
    MADE("dibitmap.init.noinfo", CreateDIBitmap(screen, &dib.header, 4, dib.rest, NULL, 0));
    MADE("dibitmap.init.memory", CreateDIBitmap(memory, &dib.header, 4, dib.rest, &dib, 0));
    MADE("dibitmap.init.nodc", CreateDIBitmap(NULL, &dib.header, 4, dib.rest, &dib, 0));
    MADE("dibitmap.usage2", CreateDIBitmap(screen, &dib.header, 4, dib.rest, &dib, 2));
    MADE("dibitmap.usage3", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 3));
    MADE("dibitmap.init8", CreateDIBitmap(screen, &dib.header, 8, dib.rest, &dib, 0));
    dib.header.height = -2;
    MADE("dibitmap.topdown", CreateDIBitmap(screen, &dib.header, 4, dib.rest, &dib, 0));
    MADE("dibitmap.topdown.noinit", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    dib.header.height = 0;
    MADE("dibitmap.height0", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    dib.header.height = 2;
    dib.header.width = -4;
    MADE("dibitmap.width.minus", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    dib.header.width = 0;
    MADE("dibitmap.width0", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    header(4, 2, 24);
    dib.rest[0] = 0x44112233u;
    dib.rest[1] = 0x88775566u;
    dib.rest[2] = 0xCCBBAA99u;
    dib.rest[3] = 0x00FFEEDDu;
    MADE("dibitmap.init24", CreateDIBitmap(screen, &dib.header, 4, dib.rest, &dib, 0));
    header(4, 2, 8);
    dib.header.clr_used = 3;
    dib.rest[0] = 0x00112233u;
    dib.rest[1] = 0x00445566u;
    dib.rest[2] = 0x00778899u;
    dib.rest[3] = 0x00020100u;
    dib.rest[4] = 0x02010002u;
    MADE("dibitmap.init8bpp", CreateDIBitmap(screen, &dib.header, 4, dib.rest + 3, &dib, 0));
    header(4, 2, 32);
    MADE("dibitmap.nobits", CreateDIBitmap(screen, &dib.header, 4, NULL, &dib, 0));
    MADE("dibitmap.header.null", CreateDIBitmap(screen, NULL, 0, NULL, NULL, 0));
    header(5, 2, 1);
    dib.rest[0] = 0x00FF0000u;
    dib.rest[1] = 0x000000FFu;
    dib.rest[2] = 0x000000A8u;
    dib.rest[3] = 0x00000050u;
    MADE("dibitmap.mono.noinit", CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0));
    MADE("dibitmap.mono.nodc", CreateDIBitmap(NULL, &dib.header, 0, NULL, NULL, 0));
    MADE("dibitmap.mono.memory", CreateDIBitmap(memory, &dib.header, 0, NULL, NULL, 0));
    MADE("dibitmap.mono.init", CreateDIBitmap(screen, &dib.header, 4, dib.rest + 2, &dib, 0));
    MADE("dibitmap.mono.init.nodc", CreateDIBitmap(NULL, &dib.header, 4, dib.rest + 2, &dib, 0));
    bitmap = CreateCompatibleBitmap(screen, 4, 4);
    SelectObject(memory, bitmap);
    MADE("dibitmap.mono.colormemory", CreateDIBitmap(memory, &dib.header, 4, dib.rest + 2, &dib, 0));
    DeleteDC(memory);
    DeleteObject(bitmap);
}

static void patterns(void) {
    static const WORD mono[] = {0x0080, 0x0040, 0x0020, 0x0010, 0x0008, 0x0004, 0x0002, 0x0001, 0x00FF, 0x00FF};
    static const WORD small[] = {0x00A0, 0x0040, 0x00E0};
    HBITMAP bitmap;
    HDC memory;
    HGDIOBJ old;
    HANDLE global;
    DWORD *at;
    int x;
    int y;
    SetTextColor(canvas, 0x00112233u);
    SetBkColor(canvas, 0x00AABBCCu);
    bitmap = CreateBitmap(8, 8, 1, 1, mono);
    BRUSHED("pattern.mono8", CreatePatternBrush(bitmap));
    DeleteObject(bitmap);
    bitmap = CreateBitmap(3, 3, 1, 1, small);
    BRUSHED("pattern.mono3", CreatePatternBrush(bitmap));
    DeleteObject(bitmap);
    bitmap = CreateBitmap(8, 10, 1, 1, mono);
    BRUSHED("pattern.mono8x10", CreatePatternBrush(bitmap));
    DeleteObject(bitmap);
    memory = CreateCompatibleDC(NULL);
    bitmap = CreateCompatibleBitmap(screen, 9, 5);
    old = SelectObject(memory, bitmap);
    for (y = 0; y < 5; y++) {
        for (x = 0; x < 9; x++) {
            SetPixel(memory, x, y, RGB(x * 16, y * 16, x + y));
        }
    }
    BRUSHED("pattern.selected", CreatePatternBrush(bitmap));
    SelectObject(memory, old);
    BRUSHED("pattern.color9x5", CreatePatternBrush(bitmap));
    /* 作った後にビットマップを変えて消しても、ブラシは作ったときの模様か。 */
    {
        HBRUSH brush = CreatePatternBrush(bitmap);
        SelectObject(memory, bitmap);
        PatBlt(memory, 0, 0, 9, 5, WHITENESS);
        SelectObject(memory, old);
        DeleteObject(bitmap);
        BRUSHED("pattern.changed", brush);
    }
    DeleteDC(memory);
    header(3, 2, 32);
    bitmap = CreateDIBSection(NULL, &dib, 0, (LPVOID *)&at, NULL, 0);
    for (x = 0; x < 6; x++) {
        at[x] = 0x80112233u * (x + 1);
    }
    BRUSHED("pattern.dib32", CreatePatternBrush(bitmap));
    DeleteObject(bitmap);
    header(8, 2, 1);
    dib.rest[0] = 0x00FF0000u;
    dib.rest[1] = 0x0000FF00u;
    bitmap = CreateDIBSection(NULL, &dib, 0, (LPVOID *)&at, NULL, 0);
    at[0] = 0x81;
    at[1] = 0x18;
    BRUSHED("pattern.dib1", CreatePatternBrush(bitmap));
    DeleteObject(bitmap);
    BRUSHED("pattern.null", CreatePatternBrush(NULL));
    BRUSHED("pattern.notbitmap", CreatePatternBrush((HBITMAP)GetStockObject(0)));
    BRUSHED("pattern.stock", CreatePatternBrush((HBITMAP)GetStockObject(21)));
    BRUSHED("pattern.deleted", CreatePatternBrush(bitmap));

    header(8, 8, 1);
    dib.rest[0] = 0x00FF0000u;
    dib.rest[1] = 0x0000FF00u;
    for (y = 0; y < 8; y++) {
        dib.rest[2 + y] = 0x80u >> y;
    }
    global = GlobalAlloc(2, 40 + 8 + 32);
    at = GlobalLock(global);
    for (x = 0; x < 20; x++) {
        at[x] = ((DWORD *)&dib)[x];
    }
    GlobalUnlock(global);
    BRUSHED("dibpattern.mono", CreateDIBPatternBrush(global, 0));
    BRUSHED("dibpattern.usage3", CreateDIBPatternBrush(global, 3));
    GlobalFree(global);
    /* 8x8 でない詰めた DIB も、そのままの大きさで並べるか。 */
    global = GlobalAlloc(2, 40 + 60);
    header(3, 5, 32);
    at = GlobalLock(global);
    for (x = 0; x < 10; x++) {
        at[x] = ((DWORD *)&dib)[x];
    }
    for (x = 0; x < 15; x++) {
        at[10 + x] = 0x80010305u * (x + 1);
    }
    BRUSHED("dibpattern.small", CreateDIBPatternBrush(global, 0));
    BRUSHED("dibpattern.pointer", CreateDIBPatternBrushPt(at, 0));
    at[2] = 0xFFFFFFFBu;
    BRUSHED("dibpattern.topdown", CreateDIBPatternBrushPt(at, 0));
    GlobalUnlock(global);
    GlobalFree(global);
    header(10, 2, 24);
    {
        static DWORD wide[10 + 16];
        for (x = 0; x < 10; x++) {
            wide[x] = ((DWORD *)&dib)[x];
        }
        for (x = 0; x < 16; x++) {
            wide[10 + x] = 0x01020408u * (x + 1);
        }
        BRUSHED("dibpattern.wide", CreateDIBPatternBrushPt(wide, 0));
    }
    BRUSHED("dibpattern.null", CreateDIBPatternBrush(NULL, 0));
}

static void lines(void) {
    static const POINT points[] = {{1, 1}, {5, 1}, {5, 4}, {7, 0}, {7, 6}, {0, 8}, {3, 11}, {6, 8}, {9, 11}};
    static const DWORD three[] = {3, 2, 4};
    static const DWORD short_[] = {3, 1, 4};
    static const DWORD zero[] = {3, 0, 4};
    DWORD at[2];
    MoveToEx(canvas, 11, 11, NULL);
    clear();
    ANSWER("polypolyline.three", PolyPolyline(canvas, points, three, 3));
    show(" drawn", SIDE);
    GetCurrentPositionEx(canvas, (POINT *)at);
    words(" position", at, 2);
    clear();
    ANSWER("polypolyline.one", PolyPolyline(canvas, points, short_, 3));
    show(" drawn", SIDE);
    clear();
    ANSWER("polypolyline.zero", PolyPolyline(canvas, points, zero, 3));
    show(" drawn", SIDE);
    clear();
    ANSWER("polypolyline.none", PolyPolyline(canvas, points, three, 0));
    show(" drawn", 2);
    ANSWER("polypolyline.nulldc", PolyPolyline(NULL, points, three, 3));
    clear();
    ANSWER("setpixelv", SetPixelV(canvas, 1, 0, 0x00123456u));
    ANSWER("setpixelv.high", SetPixelV(canvas, 2, 0, 0xFF123456u));
    ANSWER("setpixelv.outside", SetPixelV(canvas, SIDE, 0, 0x00123456u));
    ANSWER("setpixelv.minus", SetPixelV(canvas, -1, 0, 0x00123456u));
    ANSWER("setpixelv.nulldc", SetPixelV(NULL, 0, 0, 0x00123456u));
    IntersectClipRect(canvas, 4, 0, 6, 2);
    ANSWER("setpixelv.clipped", SetPixelV(canvas, 3, 0, 0x00123456u));
    ANSWER("setpixelv.inside", SetPixelV(canvas, 4, 0, 0x00123456u));
    show(" drawn", 2);
    SelectClipRgn(canvas, NULL);
}

void entry(void) {
    static BITMAPINFO256 info;
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    canvas = CreateCompatibleDC(NULL);
    other = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = SIDE;
    info.header.height = -SIDE;
    info.header.planes = 1;
    info.header.bit_count = 32;
    bitmap = CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0);
    SelectObject(canvas, bitmap);
    indirect();
    discardable();
    dibitmap();
    patterns();
    lines();
    ExitProcess(42);
}
