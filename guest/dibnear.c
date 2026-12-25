/*
 * 色表のある面 (8・4・1 ビットの DIB セクション) へ描く色が、どの番号になるか。
 *
 * 色表ごとに、模様のブラシ・転送・点・単色のブラシで同じ色の並びを描き、書かれた番号を 4 つずつ一語に詰めて書く。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateDIBPatternBrushPt(const void *packed, UINT usage);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

IMPORT int WINAPI SetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, const void *bits, const void *info, UINT usage);
IMPORT int WINAPI SetDIBitsToDevice(HDC dc, int x, int y, DWORD width, DWORD height, int sx, int sy, UINT start, UINT lines, const void *bits, const void *info, UINT usage);
IMPORT int WINAPI StretchDIBits(HDC dc, int x, int y, int width, int height, int sx, int sy, int swidth, int sheight, const void *bits, const void *info, UINT usage, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int width, int height, HDC src, int sx, int sy, int swidth, int sheight, DWORD rop);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);

#define COUNT 24
#define WIDE 32

static BITMAPINFO256 info;
static BITMAPINFO256 packed;
static HDC target;
static BYTE *pixels;
static WORD depth;
static HDC screen;

/* 0x00RRGGBB の色。 */
static const DWORD colors[COUNT] = {
    0x000000, 0xFFFFFF, 0x080000, 0x100000, 0x131211, 0x232221, 0x333231, 0x0A0000, 0xFF0000, 0x00FF00, 0x0000FF, 0x808080,
    0x7F7F7F, 0x818181, 0xC0C0C0, 0x123456, 0xFEFEFE, 0xFFFEFF, 0x040000, 0x0C0000, 0xF80000, 0x800000, 0x010101, 0x550000,
};

/*
 * 直の色の画素から写す色。8 ビットの面では、色表の色と上の 5 ビットずつが同じ色だけにする
 * (他の色の番号は、Windows でも走るたびに変わることがある)。
 */
static DWORD used[COUNT];

static DWORD red(DWORD i) { return (i & 31) << 19; }
static DWORD grey(DWORD i) { DWORD v = depth == 8 ? i : i * 17; return v << 16 | v << 8 | v; }
static DWORD mixed(DWORD i) { return (i * 0x3D71C9u + 0x204080u) & 0xFFFFFF; }
static DWORD black_white(DWORD i) { return i ? 0xFFFFFF : 0; }
static DWORD white_black(DWORD i) { return i ? 0 : 0xFFFFFF; }
static DWORD listed(DWORD i) { return colors[i % COUNT]; }
static DWORD tail(DWORD i) { return colors[COUNT - 1 - i % COUNT]; }
static DWORD twins(DWORD i) { return i < 2 ? 0x808080 : 0x808080 + (i >> 1); }

static HBITMAP section(int width, WORD bits, DWORD (*table)(DWORD), void **at) {
    DWORD i;
    info.header.size = 40;
    info.header.width = width;
    info.header.height = -1;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; i < 256; i++) {
        *(DWORD *)&info.colors[i] = table(i);
    }
    return CreateDIBSection(NULL, &info, 0, at, NULL, 0);
}

static COLORREF swapped(DWORD color) {
    return (color & 255) << 16 | (color & 0xFF00) | color >> 16;
}

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * depth / 8; i++) {
        pixels[i] = 0;
    }
}

static BYTE at(int x) {
    int bit = x * depth;
    return (BYTE)(pixels[bit / 8] >> (8 - depth - bit % 8)) & (BYTE)((1 << depth) - 1);
}

static void show(const char *name) {
    DWORD got[COUNT / 4];
    int x;
    GdiFlush();
    for (x = 0; x < COUNT; x += 4) {
        got[x / 4] = (DWORD)at(x) << 24 | (DWORD)at(x + 1) << 16 | (DWORD)at(x + 2) << 8 | at(x + 3);
    }
    words(name, got, COUNT / 4);
}

static void with_brush(int x, int width, HBRUSH brush, DWORD rop) {
    HGDIOBJ old = SelectObject(target, brush);
    PatBlt(target, x, 0, width, 1, rop);
    SelectObject(target, old);
    DeleteObject(brush);
}

static HBITMAP colored(int width, WORD bits, const DWORD *from) {
    void *data;
    HBITMAP bitmap = section(width, bits, listed, &data);
    int i;
    for (i = 0; i < width; i++) {
        DWORD color = from[i];
        if (bits == 32) {
            ((DWORD *)data)[i] = color;
        } else if (bits == 24) {
            BYTE *byte = (BYTE *)data + 3 * i;
            byte[0] = (BYTE)color;
            byte[1] = (BYTE)(color >> 8);
            byte[2] = (BYTE)(color >> 16);
        } else if (bits == 16) {
            ((WORD *)data)[i] = (WORD)(color >> 19 << 10 | (color >> 11 & 31) << 5 | (color >> 3 & 31));
        } else {
            ((BYTE *)data)[i] = (BYTE)i;
        }
    }
    return bitmap;
}

static void pattern(const char *name, WORD bits, DWORD rop) {
    HBITMAP bitmap = colored(COUNT, bits, used);
    clear();
    with_brush(0, COUNT, CreatePatternBrush(bitmap), rop);
    DeleteObject(bitmap);
    show(name);
}

static void blit(const char *name, WORD bits) {
    HDC source = CreateCompatibleDC(NULL);
    HBITMAP bitmap = colored(COUNT, bits, used);
    HGDIOBJ old = SelectObject(source, bitmap);
    clear();
    BitBlt(target, 0, 0, COUNT, 1, source, 0, 0, SRCCOPY);
    show(name);
    SelectObject(source, old);
    DeleteDC(source);
    DeleteObject(bitmap);
}

/* メモリの DIB からの転送と、伸縮する転送。 */
static void memory(HGDIOBJ other, HBITMAP bitmap) {
    static DWORD bits[WIDE];
    HDC source = CreateCompatibleDC(NULL);
    HBITMAP from = colored(COUNT, 32, colors);
    HGDIOBJ old = SelectObject(source, from);
    int i;
    for (i = 0; i < WIDE; i++) {
        bits[i] = used[i % COUNT];
    }
    packed.header.size = 40;
    packed.header.width = WIDE;
    packed.header.height = 1;
    packed.header.planes = 1;
    packed.header.bit_count = 32;
    clear();
    SelectObject(target, other);
    SetDIBits(target, bitmap, 0, 1, bits, &packed, 0);
    SelectObject(target, bitmap);
    show(" set.dibits");
    clear();
    SetDIBitsToDevice(target, 0, 0, COUNT, 1, 0, 0, 0, 1, bits, &packed, 0);
    show(" to.device");
    clear();
    StretchDIBits(target, 0, 0, COUNT, 1, 0, 0, COUNT, 1, bits, &packed, 0, SRCCOPY);
    show(" stretch.dibits");
    SetStretchBltMode(target, 3);
    for (i = 0; i < COUNT; i++) {
        bits[i] = colors[i];
    }
    clear();
    StretchDIBits(target, 0, 0, COUNT, 1, 0, 0, COUNT / 2, 1, bits, &packed, 0, SRCCOPY);
    show(" stretch.dibits.half");
    clear();
    StretchBlt(target, 0, 0, COUNT, 1, source, 0, 0, COUNT / 2, 1, SRCCOPY);
    show(" stretch.half");
    clear();
    StretchBlt(target, 0, 0, COUNT, 1, source, COUNT / 2, 0, COUNT / 2, 1, SRCCOPY);
    show(" stretch.rest");
    SelectObject(source, old);
    DeleteObject(from);
    from = colored(COUNT, 32, used);
    old = SelectObject(source, from);
    clear();
    StretchBlt(target, 0, 0, COUNT, 1, source, 0, 0, COUNT, 1, SRCCOPY);
    show(" stretch.whole");
    SelectObject(source, old);
    DeleteDC(source);
    DeleteObject(from);
}

static void all(const char *name, WORD bits, DWORD (*table)(DWORD)) {
    HBITMAP bitmap;
    HGDIOBJ old;
    HDC source = CreateCompatibleDC(NULL);
    HBITMAP device = CreateCompatibleBitmap(screen, COUNT, 1);
    int i;
    depth = bits;
    bitmap = section(WIDE, bits, table, (void **)&pixels);
    for (i = 0; i < COUNT; i++) {
        used[i] = bits == 8 ? (table((DWORD)i * 11) & 0xF8F8F8u) | ((DWORD)i * 0x010305u & 0x070707u) : colors[i];
    }
    old = SelectObject(target, bitmap);
    SelectObject(source, device);
    put(name);
    put(":\r\n");
    clear();
    for (i = 0; i < COUNT; i++) {
        HBITMAP one = colored(1, 32, used + i);
        with_brush(i, 1, CreatePatternBrush(one), PATCOPY);
        DeleteObject(one);
    }
    show(" single");
    pattern(" pattern32", 32, PATCOPY);
    pattern(" pattern24", 24, PATCOPY);
    pattern(" pattern16", 16, PATCOPY);
    pattern(" pattern8", 8, PATCOPY);
    pattern(" invert32", 32, 0x005A0049u);
    clear();
    packed.header.size = 40;
    packed.header.width = 6;
    packed.header.height = 1;
    packed.header.planes = 1;
    packed.header.bit_count = 32;
    for (i = 0; i < COUNT; i += 6) {
        int j;
        for (j = 0; j < 6; j++) {
            ((DWORD *)packed.colors)[j] = used[i + j];
        }
        SetBrushOrgEx(target, i, 0, NULL);
        with_brush(i, 6, CreateDIBPatternBrushPt(&packed, 0), PATCOPY);
    }
    SetBrushOrgEx(target, 0, 0, NULL);
    show(" packed32");
    for (i = 0; i < COUNT; i++) {
        SetPixel(source, i, 0, swapped(used[i]));
    }
    clear();
    SelectObject(source, GetStockObject(0));
    BitBlt(target, 0, 0, COUNT, 1, source, 0, 0, SRCCOPY);
    show(" blit.device");
    DeleteDC(source);
    clear();
    with_brush(0, COUNT, CreatePatternBrush(device), PATCOPY);
    show(" pattern.device");
    DeleteObject(device);
    blit(" blit32", 32);
    blit(" blit24", 24);
    blit(" blit16", 16);
    blit(" blit8", 8);
    clear();
    for (i = 0; i < COUNT; i++) {
        SetPixel(target, i, 0, swapped(colors[i]));
    }
    show(" pixel");
    clear();
    for (i = 0; i < COUNT; i++) {
        with_brush(i, 1, CreateSolidBrush(swapped(colors[i])), PATCOPY);
    }
    show(" solid");
    memory(old, bitmap);
    clear();
    with_brush(0, COUNT, CreateHatchBrush(1, 0x123456), PATCOPY);
    show(" hatch");
    SetTextColor(target, 0x000008);
    SetBkColor(target, 0x000010);
    pattern(" back.pattern32", 32, PATCOPY);
    blit(" back.blit32", 32);
    blit(" back.blit8", 8);
    SetBkColor(target, 0x000008);
    pattern(" same.pattern32", 32, PATCOPY);
    pattern(" same.pattern8", 8, PATCOPY);
    blit(" same.blit32", 32);
    SetTextColor(target, 0);
    SetBkColor(target, 0xFFFFFF);
    SelectObject(target, old);
    DeleteObject(bitmap);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    screen = GetDC(NULL);
    all("red8", 8, red);
    all("grey8", 8, grey);
    all("mixed8", 8, mixed);
    all("listed8", 8, listed);
    all("tail8", 8, tail);
    all("twins8", 8, twins);
    all("red4", 4, red);
    all("grey4", 4, grey);
    all("mixed4", 4, mixed);
    all("listed4", 4, listed);
    all("tail4", 4, tail);
    all("red1", 1, red);
    all("mixed1", 1, mixed);
    all("black_white1", 1, black_white);
    all("white_black1", 1, white_black);
    all("tail1", 1, tail);
    all("twins1", 1, twins);
    ReleaseDC(NULL, screen);
    ExitProcess(42);
}
