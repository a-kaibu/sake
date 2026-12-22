/*
 * 画面と互換のビットマップの画素を GetDIBits で読むゲスト。吉里吉里は画面の DC と互換の 32x32 のビットマップを
 * WHITENESS で塗り、GetDIBits で読んだ画素の形で画面の深さを知る。GetDIBColorTable を 8 ビットを超える DIB を選んだ DC と、
 * 画面と互換のビットマップを選んだ DC に問う答えも書く。
 *
 * 画素の並びは行ごとに 16 進で書く (塗り残しは EE)。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u

static BITMAPINFO256 info;
static DWORD pixels[32 * 33];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void ask(const char *name, HDC dc, HBITMAP bitmap, LONG width, LONG height, WORD bpp, UINT start, UINT lines, DWORD words) {
    int got;
    DWORD i;
    for (i = 0; i < sizeof(pixels) / 4; i++) {
        pixels[i] = 0xEEEEEEEEu;
    }
    for (i = 0; i < 256; i++) {
        ((DWORD *)info.colors)[i] = 0xEEEEEEEEu;
    }
    info.header.size = 40;
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = bpp;
    info.header.compression = BI_RGB;
    info.header.size_image = 77;
    info.header.x_per_meter = 77;
    info.header.y_per_meter = 77;
    info.header.clr_used = 77;
    info.header.clr_important = 77;
    if (bpp <= 8) {
        info.header.clr_used = 0;
        info.header.clr_important = 0;
    }
    SetLastError(MARK);
    got = GetDIBits(dc, bitmap, start, lines, pixels, &info, DIB_RGB_COLORS);
    put(name);
    put_value(" returned", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" image", info.header.size_image);
    put_value(" xppm", (DWORD)info.header.x_per_meter);
    put_value(" yppm", (DWORD)info.header.y_per_meter);
    put_value(" used", info.header.clr_used);
    put_value(" important", info.header.clr_important);
    put_value(" color0", ((DWORD *)info.colors)[0]);
    put_value(" color1", ((DWORD *)info.colors)[1]);
    put_value(" color255", ((DWORD *)info.colors)[255]);
    put("\r\n");
    for (i = 0; i < words; i++) {
        if (i % 8 == 0) {
            put(" ");
        }
        put(" ");
        put_hex(pixels[i]);
        if (i % 8 == 7 || i + 1 == words) {
            put("\r\n");
        }
    }
}

static void table(const char *name, HDC dc, UINT start, UINT count) {
    RGBQUAD colors[256];
    DWORD i;
    UINT got;
    for (i = 0; i < 256; i++) {
        ((DWORD *)colors)[i] = 0xEEEEEEEEu;
    }
    SetLastError(MARK);
    got = GetDIBColorTable(dc, start, count, colors);
    put(name);
    put_value(" returned", got);
    put_value(" error", GetLastError());
    put_value(" first", ((DWORD *)colors)[0]);
    put("\r\n");
}

void entry(void) {
    HDC screen;
    HDC dc;
    HBITMAP bitmap;
    HBITMAP small;
    HBITMAP dib;
    HGDIOBJ old;
    LPVOID bits = NULL;
    WORD depth;
    static const WORD depths[] = {32, 24, 16};
    int x;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("compatbits: start\r\n");
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    bitmap = CreateCompatibleBitmap(screen, 32, 32);
    small = CreateCompatibleBitmap(screen, 4, 3);
    old = SelectObject(dc, bitmap);
    line("white", (DWORD)PatBlt(dc, 0, 0, 32, 32, WHITENESS));
    ask("selected", dc, bitmap, 32, 32, 32, 0, 32, 1024);
    SelectObject(dc, old);
    ask("white.screen", screen, bitmap, 32, 32, 32, 0, 32, 16);
    ask("white.top_down", dc, bitmap, 32, -32, 32, 0, 32, 16);
    ask("white.24", dc, bitmap, 32, 32, 24, 0, 32, 25);
    ask("fresh", dc, small, 4, 3, 32, 0, 3, 13);
    SelectObject(dc, small);
    for (x = 0; x < 12; x++) {
        SetPixel(dc, x % 4, x / 4, RGB(0x10 + x, 0x40 + 3 * x, 0x80 + 5 * x));
    }
    SelectObject(dc, old);
    for (x = 0; x < 3; x++) {
        depth = depths[x];
        put_value("depth", depth);
        put("\r\n");
        ask(" up", dc, small, 4, 3, depth, 0, 3, 13);
        ask(" down", dc, small, 4, -3, depth, 0, 3, 13);
        ask(" part", dc, small, 4, 3, depth, 1, 1, 13);
        ask(" over", dc, small, 4, 3, depth, 0, 9, 13);
        ask(" beyond", dc, small, 4, 3, depth, 5, 2, 13);
    }
    SelectObject(dc, small);
    PatBlt(dc, 0, 0, 4, 3, BLACKNESS);
    SelectObject(dc, old);
    ask("black", dc, small, 4, 3, 32, 0, 3, 13);
    SelectObject(dc, small);
    table("table.compatible", dc, 0, 256);
    for (x = 0; x < 3; x++) {
        info.header.size = 40;
        info.header.width = 4;
        info.header.height = 3;
        info.header.planes = 1;
        info.header.bit_count = depths[x];
        info.header.compression = BI_RGB;
        info.header.size_image = 0;
        info.header.x_per_meter = 0;
        info.header.y_per_meter = 0;
        info.header.clr_used = 0;
        info.header.clr_important = 0;
        dib = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &bits, NULL, 0);
        SelectObject(dc, dib);
        put_value("depth", depths[x]);
        put("\r\n");
        table(" table", dc, 0, 256);
        table(" table.zero", dc, 0, 0);
        table(" table.beyond", dc, 256, 1);
        SelectObject(dc, old);
        DeleteObject(dib);
    }
    table("table.initial", dc, 0, 256);
    DeleteObject(small);
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
    put("compatbits: end\r\n");
    ExitProcess(42);
}
