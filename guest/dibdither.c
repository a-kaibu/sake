/*
 * 模様と網かけのブラシで 1 ビットの面を塗ったときの網かけ。
 *
 * 行ごとの 16 ビットを二行ずつ一語にして、DIB セクションと白黒の装置のビットマップの両方を書く。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG size, void *out);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);

static BITMAPINFO256 info;
static HDC target;
static DWORD *pixels;
static HDC device;
static HBITMAP mono;

static HBITMAP section(int width, int height, WORD bits, void **at) {
    info.header.size = 40;
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    return CreateDIBSection(NULL, &info, 0, at, NULL, 0);
}

static void two(DWORD zero, DWORD one) {
    *(DWORD *)&info.colors[0] = zero;
    *(DWORD *)&info.colors[1] = one;
}

/* 色 color から画素ごとに step ずつ進む、32 ビットの模様。 */
static HBRUSH brush_of(int width, int height, DWORD color, DWORD step) {
    DWORD *data;
    HBITMAP bitmap = section(width, height, 32, (void **)&data);
    HBRUSH brush;
    int i;
    for (i = 0; i < width * height; i++) {
        data[i] = color + (DWORD)i * step;
    }
    brush = CreatePatternBrush(bitmap);
    DeleteObject(bitmap);
    return brush;
}

static void print(const char *name, const BYTE *bytes, int stride) {
    DWORD rows[8];
    int i;
    for (i = 0; i < 8; i++) {
        const BYTE *a = bytes + 2 * i * stride;
        const BYTE *b = a + stride;
        rows[i] = (DWORD)a[0] << 24 | (DWORD)a[1] << 16 | (DWORD)b[0] << 8 | b[1];
    }
    words(name, rows, 8);
}

static void fill(HDC dc, HBRUSH brush, int x, int y) {
    HGDIOBJ old = SelectObject(dc, brush);
    SetBrushOrgEx(dc, x, y, NULL);
    PatBlt(dc, 0, 0, 16, 16, PATCOPY);
    GdiFlush();
    SelectObject(dc, old);
}

static void show(const char *name, HBRUSH brush, int x, int y) {
    WORD lines[16];
    fill(target, brush, x, y);
    print(name, (const BYTE *)pixels, 4);
    fill(device, brush, x, y);
    GetBitmapBits(mono, sizeof lines, lines);
    print(" device", (const BYTE *)lines, 2);
    DeleteObject(brush);
}

/* 一色の模様の白い画素の数を、色ごとに 8 つずつ書く。 */
static void counts(const char *name, DWORD color, DWORD step, int lines) {
    int i;
    for (i = 0; i < lines; i++) {
        DWORD found[8];
        int k;
        for (k = 0; k < 8; k++) {
            HBRUSH brush = brush_of(16, 16, color & 0xFFFFFF, 0);
            DWORD sum = 0;
            int y;
            fill(target, brush, 0, 0);
            DeleteObject(brush);
            for (y = 0; y < 16; y++) {
                DWORD bits = pixels[y] & 0xFFFF;
                while (bits) {
                    sum += bits & 1;
                    bits >>= 1;
                }
            }
            found[k] = sum;
            color += step;
        }
        words(name, found, 8);
    }
}

/* 色表のある DIB セクションと 16 ビットの模様。 */
static void sources(void) {
    static const WORD depths[] = {4, 8, 16, 24, 32, 16};
    static const char *const names[] = {"s4", "s8", "s16", "s24", "s32", "s565"};
    int k;
    for (k = 0; k < 6; k++) {
        BYTE *data;
        HBITMAP bitmap;
        int i;
        for (i = 0; i < 256; i++) {
            *(DWORD *)&info.colors[i] = 0x202020u + (DWORD)i * (depths[k] == 4 ? 0x0C0D0Eu : 0x000100u);
        }
        info.header.compression = k == 5 ? 3 : 0;
        if (k == 5) {
            *(DWORD *)&info.colors[0] = 0xF800;
            *(DWORD *)&info.colors[1] = 0x07E0;
            *(DWORD *)&info.colors[2] = 0x001F;
        }
        bitmap = section(16, 16, depths[k], (void **)&data);
        info.header.compression = 0;
        for (i = 0; i < 16 * 16 * depths[k] / 8; i++) {
            data[i] = (BYTE)(i * 37 + 11);
        }
        GdiFlush();
        show(names[k], CreatePatternBrush(bitmap), 0, 0);
        DeleteObject(bitmap);
    }
}

/* 白に近い色を二つずつ持つ色表の模様と、色に使わないビットのある白い画素の模様。 */
static void whites(void) {
    static const WORD depths[] = {1, 4, 8, 16, 32};
    static const char *const names[] = {"w1", "w4", "w8", "w16", "w32"};
    int k;
    for (k = 0; k < 5; k++) {
        BYTE *data;
        HBITMAP bitmap;
        int i;
        for (i = 0; i < 256; i++) {
            *(DWORD *)&info.colors[i] = i % 5 == 1 ? 0xF0F0F0u : (DWORD)i * 0x010101u / 2;
        }
        bitmap = section(16, 16, depths[k], (void **)&data);
        for (i = 0; i < 16 * 16 * depths[k] / 8; i++) {
            data[i] = depths[k] >= 16 ? 0xFF : (BYTE)(i * 37 + 11);
        }
        for (i = 0; depths[k] >= 16 && i < 256; i += 3) {
            data[i * depths[k] / 8 + depths[k] / 8 - 1] = depths[k] == 16 ? 0x7F : 0;
        }
        GdiFlush();
        show(names[k], CreatePatternBrush(bitmap), 0, 0);
        DeleteObject(bitmap);
    }
}

/* 色の模様と網かけのブラシを、文字と背景の色を変えて塗る。 */
static void inks(void) {
    static const COLORREF pairs[][2] = {{0, 0xFFFFFF}, {0xFFFFFF, 0}, {0x404040, 0xC0C0C0}, {0xC0C0C0, 0x404040}, {0x0000FF, 0x00FF00}, {0x808080, 0x808080}, {0, 0}, {0xFFFFFF, 0xFFFFFF}, {0x123456, 0x123457}};
    static const WORD bits[16] = {0x5AA5, 0x0FF0, 0x3CC3, 0x00FF, 0x1234, 0x5678, 0x9ABC, 0xDEF0, 0xFFFF, 0, 0x8001, 0x4002, 0x2004, 0x1008, 0x0810, 0x0420};
    HBITMAP bitmap = CreateBitmap(16, 16, 1, 1, bits);
    int i;
    for (i = 0; i < 9; i++) {
        SetTextColor(target, pairs[i][0]);
        SetTextColor(device, pairs[i][0]);
        SetBkColor(target, pairs[i][1]);
        SetBkColor(device, pairs[i][1]);
        show("ramp", brush_of(16, 16, 0, 0x010101), 0, 0);
        show("hatch", CreateHatchBrush(5, 0x000000), 0, 0);
        show("grey", CreateHatchBrush(4, 0x808080), 1, 2);
        show("red", CreateHatchBrush(1, 0x0000FF), 0, 0);
        show("white", CreateHatchBrush(3, 0xFFFFFF), 0, 0);
        if (pairs[i][0] == pairs[i][1]) {
            show("mono", CreatePatternBrush(bitmap), 0, 0);
            sources();
            whites();
        }
    }
    DeleteObject(bitmap);
    SetTextColor(target, 0);
    SetTextColor(device, 0);
    SetBkColor(target, 0xFFFFFF);
    SetBkColor(device, 0xFFFFFF);
}

void entry(void) {
    static const DWORD tables[][2] = {{0xFFFFFF, 0}, {0xC02020, 0x20C0C0}, {0x606060, 0x404040}, {0x808080, 0x808080}, {0xFFFFFF, 0xF0F0F0}};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    device = CreateCompatibleDC(NULL);
    two(0, 0xFFFFFF);
    SelectObject(target, section(16, 16, 1, (void **)&pixels));
    mono = CreateBitmap(16, 16, 1, 1, NULL);
    SelectObject(device, mono);
    put("grey\r\n");
    for (i = 0; i < 256; i += 15) {
        show("", brush_of(16, 16, i * 0x010101, 0), 0, 0);
    }
    put("counts\r\n");
    counts("grey", 0, 0x010101, 32);
    counts("blue", 0, 0x000001, 32);
    counts("green", 0, 0x000100, 32);
    counts("red", 0, 0x010000, 32);
    counts("mixed", 0x204080, 0x3D71C9, 64);
    put("sizes\r\n");
    show("5x3", brush_of(5, 3, 0x808080, 0), 0, 0);
    show("1x1", brush_of(1, 1, 0x808080, 0), 0, 0);
    show("8x8", brush_of(8, 8, 0x808080, 0), 0, 0);
    show("7x16", brush_of(7, 16, 0x606060, 0), 0, 0);
    show("16x7", brush_of(16, 7, 0xA0A0A0, 0), 0, 0);
    show("40x40", brush_of(40, 40, 0x808080, 0), 0, 0);
    show("moved", brush_of(16, 16, 0x505050, 0), 3, 5);
    show("back", brush_of(16, 16, 0x505050, 0), -3, -5);
    show("ramp16", brush_of(16, 16, 0, 0x010101), 0, 0);
    show("ramp9", brush_of(9, 9, 0, 0x030303), 0, 0);
    show("moved9", brush_of(9, 9, 0, 0x030303), 4, 7);
    show("odd", brush_of(16, 16, 0x102030, 0x0713F1), 0, 0);
    put("sources\r\n");
    sources();
    put("inks\r\n");
    inks();
    put("tables\r\n");
    for (i = 0; i < 5; i++) {
        two(tables[i][0], tables[i][1]);
        SelectObject(target, section(16, 16, 1, (void **)&pixels));
        show("ramp", brush_of(16, 16, 0, 0x010101), 0, 0);
        show("odd", brush_of(16, 16, 0x102030, 0x0713F1), 0, 0);
    }
    ExitProcess(42);
}
