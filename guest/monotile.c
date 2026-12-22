/*
 * 1 ビットの模様のブラシを 1 ビットの面へ塗った画素。
 *
 * 模様の大きさ・中身 (乱数と、一部を反した市松)・二色・作り方・原点・塗り方を変える。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateDIBPatternBrushPt(const void *packed, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

#define SIDE 40
#define LARGE 44

static BITMAPINFO256 info;
static BYTE cell[LARGE][LARGE];
static HDC target;
static DWORD *pixels;
static DWORD seed = 12345;

static HBITMAP section(int width, int height, DWORD zero, DWORD one, void **at) {
    info.header.size = 40;
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 1;
    *(DWORD *)&info.colors[0] = zero;
    *(DWORD *)&info.colors[1] = one;
    return CreateDIBSection(NULL, &info, 0, at, NULL, 0);
}

static DWORD draw(void) {
    seed = seed * 1103515245u + 12345u;
    return (seed >> 16) & 255;
}

/* 模様の中身: 白の割合が share の乱数。checker なら市松を同じ割合で反したもの。 */
static void fill(int width, int height, DWORD share, int checker) {
    int x, y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            cell[y][x] = (BYTE)((draw() < share) ^ (checker & (x ^ y) & 1));
        }
    }
}

static void rows(BYTE *bits, int width, int height, int stride) {
    int x, y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < stride; x++) {
            bits[y * stride + x] = 0;
        }
        for (x = 0; x < width; x++) {
            if (cell[y][x]) {
                bits[y * stride + (x >> 3)] |= (BYTE)(0x80 >> (x & 7));
            }
        }
    }
}

enum { DEVICE, SECTION, PACKED };

static HBRUSH brush_of(int kind, int width, int height, DWORD zero, DWORD one) {
    static BYTE bits[LARGE * 8];
    static struct { BITMAPINFOHEADER header; DWORD colors[2]; BYTE bits[LARGE * 8]; } packed;
    void *at;
    HBITMAP bitmap;
    HBRUSH brush;
    if (kind == PACKED) {
        packed.header.size = 40;
        packed.header.width = width;
        packed.header.height = -height;
        packed.header.planes = 1;
        packed.header.bit_count = 1;
        packed.colors[0] = zero;
        packed.colors[1] = one;
        rows(packed.bits, width, height, ((width + 31) >> 5) * 4);
        return CreateDIBPatternBrushPt(&packed, 0);
    }
    if (kind == SECTION) {
        bitmap = section(width, height, zero, one, &at);
        rows((BYTE *)at, width, height, ((width + 31) >> 5) * 4);
        GdiFlush();
    } else {
        rows(bits, width, height, ((width + 15) >> 4) * 2);
        bitmap = CreateBitmap(width, height, 1, 1, bits);
    }
    brush = CreatePatternBrush(bitmap);
    DeleteObject(bitmap);
    return brush;
}

static void show(const char *name, HBRUSH brush, DWORD rop) {
    HGDIOBJ old = SelectObject(target, brush);
    PatBlt(target, 0, 0, SIDE, SIDE, rop);
    GdiFlush();
    SelectObject(target, old);
    DeleteObject(brush);
    words(name, pixels, SIDE * 2);
}

static void color(COLORREF text, COLORREF back) {
    SetTextColor(target, text);
    SetBkColor(target, back);
}

void entry(void) {
    static const BYTE sizes[][2] = {{1, 1}, {1, 6}, {6, 1}, {2, 2}, {2, 5}, {5, 2}, {3, 3}, {4, 4}, {5, 7}, {8, 8}, {9, 6}, {16, 16}, {17, 17}, {24, 40}, {40, 33}, {44, 44}};
    static const DWORD palettes[][2] = {{0x404040, 0xC0C0C0}, {0xFFFFFF, 0}, {0x0000FF, 0xFF8000}, {0x808080, 0x818181}, {0x112233, 0x112233}};
    int i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    SelectObject(target, section(SIDE, SIDE, 0, 0xFFFFFF, (void **)&pixels));
    for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++) {
        for (k = 0; k < 2; k++) {
            fill(sizes[i][0], sizes[i][1], k ? 24 : 110, k);
            put_hex((DWORD)sizes[i][0] << 8 | sizes[i][1]);
            show(k ? " checker" : " scatter", brush_of(DEVICE, sizes[i][0], sizes[i][1], 0, 0), PATCOPY);
        }
    }
    fill(17, 17, 24, 1);
    for (i = 0; i < (int)(sizeof palettes / sizeof palettes[0]); i++) {
        color(palettes[i][0], palettes[i][1]);
        put_hex((DWORD)i);
        show(" device", brush_of(DEVICE, 17, 17, 0, 0), PATCOPY);
        color(0, 0xFFFFFF);
        show(" section", brush_of(SECTION, 17, 17, palettes[i][0], palettes[i][1]), PATCOPY);
        show(" packed", brush_of(PACKED, 17, 17, palettes[i][0], palettes[i][1]), PATCOPY);
        color(0x123456, 0x123456);
        show(" same.section", brush_of(SECTION, 17, 17, palettes[i][0], palettes[i][1]), PATCOPY);
    }
    color(0, 0xFFFFFF);
    SetBrushOrgEx(target, 3, 5, NULL);
    show("origin", brush_of(DEVICE, 17, 17, 0, 0), PATCOPY);
    show("invert", brush_of(DEVICE, 17, 17, 0, 0), PATINVERT);
    SelectObject(target, section(SIDE, SIDE, 0xFFFFFF, 0, (void **)&pixels));
    show("reversed.target", brush_of(DEVICE, 17, 17, 0, 0), PATCOPY);
    ExitProcess(42);
}
