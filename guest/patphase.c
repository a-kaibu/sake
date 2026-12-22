/*
 * ビットマップの模様のブラシの、横と縦の位相 (模様の大きさ・ブラシの原点・塗る矩形の左上・転送先の形式ごと)。
 *
 * 横に番号を並べた模様で塗り、塗った最初の画素の番号を書く。続く画素が番号の順に並ばなければ 0xFFFFFFFF を書く。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int width, int height, HDC src, int sx, int sy, int swidth, int sheight, DWORD rop);
IMPORT BOOL WINAPI MaskBlt(HDC dst, int x, int y, int width, int height, HDC src, int sx, int sy, HBITMAP mask, int mx, int my, DWORD rop);
IMPORT BOOL WINAPI FrameRgn(HDC dc, HRGN region, HBRUSH brush, int width, int height);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI FillRgn(HDC dc, HRGN region, HBRUSH brush);
IMPORT int WINAPI ExcludeClipRect(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

#define WIDE 40
#define TALL 40
#define MOST 20

static BITMAPINFO256 info;
static DWORD phases[24];

static HBITMAP section(int width, int height, WORD bits, void **at) {
    DWORD i;
    info.header.size = 40;
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; i < 256; i++) {
        *(DWORD *)&info.colors[i] = (i & 31) << 19;
    }
    return CreateDIBSection(NULL, &info, 0, at, NULL, 0);
}

#define PATINVERT 0x005A0049u
#define PATAND 0x00A000C9u

static void blank(BYTE *bits, int bytes, BYTE value) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * bytes * TALL; i++) {
        bits[i] = value;
    }
}

/* 番号 (赤の上の 5 ビット) の並ぶ模様のブラシ。down なら縦に並べる。 */
static HBRUSH ramp(int size, int down) {
    DWORD *at;
    HBITMAP bitmap = down ? section(10, size, 32, (void **)&at) : section(size, 1, 32, (void **)&at);
    HBRUSH brush;
    int i;
    for (i = 0; i < (down ? 10 * size : size); i++) {
        at[i] = (DWORD)(down ? i / 10 : i) << 19;
    }
    brush = CreatePatternBrush(bitmap);
    DeleteObject(bitmap);
    return brush;
}

static DWORD number(const BYTE *bits, int bytes, int x, int y) {
    const BYTE *at = bits + y * ((WIDE * bytes + 3) & ~3) + x * bytes;
    if (bytes == 4 || bytes == 3) {
        return (DWORD)at[2] >> 3;
    }
    return bytes == 2 ? ((DWORD)at[1] >> 2) & 31 : (DWORD)at[0] & 31;
}

static const int origins[] = {-100, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 37, 100, 1000};

/* 転送先 dc (bits の写しは copy の DC へ) を、大きさ size の模様で塗った位相。 */
static void sweep(const char *name, HDC dc, HDC copy, BYTE *bits, int bytes, int down, int left, int wide, DWORD rop) {
    int size;
    put(name);
    put(":\r\n");
    for (size = 1; size <= MOST; size++) {
        HBRUSH brush = ramp(size, down);
        HGDIOBJ old = SelectObject(dc, brush);
        DWORD i;
        for (i = 0; i < 24; i++) {
            DWORD first;
            int step;
            if (rop != PATCOPY) {
                blank(bits, bytes, rop == PATAND ? 0xFF : 0);
            }
            SetBrushOrgEx(dc, down ? 0 : origins[i], down ? origins[i] : 0, NULL);
            PatBlt(dc, down ? 0 : left, down ? left : 0, down ? 2 : wide, down ? wide : 2, rop);
            if (copy != NULL) {
                BitBlt(copy, 0, 0, WIDE, down ? TALL : 2, dc, 0, 0, SRCCOPY);
            }
            GdiFlush();
            first = number(bits, bytes, down ? 0 : left, down ? left : 0);
            phases[i] = first;
            for (step = 0; step < wide; step++) {
                if (number(bits, bytes, down ? 0 : left + step, down ? left + step : 0) != (first + (DWORD)step) % (DWORD)size) {
                    phases[i] = 0xFFFFFFFFu;
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(brush);
        words(" size", phases, 24);
    }
}

/* バイトごとに違う値の模様のブラシ。 */
static HBRUSH bytes_of(int size) {
    DWORD *at;
    HBITMAP bitmap = section(size, 1, 32, (void **)&at);
    HBRUSH brush;
    int i;
    for (i = 0; i < size; i++) {
        at[i] = 0x00131211u + (DWORD)i * 0x00101010u;
    }
    brush = CreatePatternBrush(bitmap);
    DeleteObject(bitmap);
    return brush;
}

/* 狭い模様を、ROP・切り抜き・図形ごとに塗った行。 */
static void narrow(const char *name, HDC dc, BYTE *bits, int bytes, int size) {
    static const int at[] = {0, 2, 3, 4, 9};
    HBRUSH brush = bytes_of(size);
    HGDIOBJ old = SelectObject(dc, brush);
    HGDIOBJ pen = SelectObject(dc, GetStockObject(8));
    HRGN region;
    DWORD i;
    put(name);
    put(":\r\n");
    for (i = 0; i < 5; i++) {
        SetBrushOrgEx(dc, at[i], 0, NULL);
        blank(bits, bytes, 0);
        PatBlt(dc, 1, 0, 10, 1, PATCOPY);
        GdiFlush();
        words(" copy", bits, (DWORD)(3 * bytes));
        blank(bits, bytes, 0);
        PatBlt(dc, 1, 0, 10, 1, PATINVERT);
        GdiFlush();
        words(" invert", bits, (DWORD)(3 * bytes));
        blank(bits, bytes, 0xFF);
        PatBlt(dc, 1, 0, 10, 1, PATAND);
        GdiFlush();
        words(" and", bits, (DWORD)(3 * bytes));
        IntersectClipRect(dc, 2, 0, 11, 40);
        ExcludeClipRect(dc, 4, 0, 6, 40);
        blank(bits, bytes, 0);
        PatBlt(dc, 1, 0, 10, 1, PATCOPY);
        GdiFlush();
        words(" clipped", bits, (DWORD)(3 * bytes));
        SelectClipRgn(dc, NULL);
        blank(bits, bytes, 0);
        Rectangle(dc, 1, 0, 11, 3);
        GdiFlush();
        words(" rectangle", bits, (DWORD)(3 * bytes));
        blank(bits, bytes, 0);
        region = CreateRectRgn(1, 0, 11, 1);
        FillRgn(dc, region, brush);
        DeleteObject(region);
        GdiFlush();
        words(" region", bits, (DWORD)(3 * bytes));
        blank(bits, bytes, 0);
        Ellipse(dc, 0, 0, 12, 9);
        GdiFlush();
        words(" ellipse.1", bits + ((WIDE * bytes + 3) & ~3), (DWORD)(3 * bytes));
        words(" ellipse.4", bits + 4 * ((WIDE * bytes + 3) & ~3), (DWORD)(3 * bytes));
    }
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}

/* 模様を使う ROP の番号ごとに、大きさ size の模様を負の位相から塗った行。source があれば転送元に使う。 */
static void operations(const char *name, HDC dc, BYTE *bits, int bytes, int size, HDC source) {
    static const BYTE patterned[] = {0x05, 0x0A, 0x0F, 0x50, 0x5A, 0x5F, 0xA0, 0xA5, 0xAF, 0xF0, 0xF5, 0xFA};
    static const BYTE sourced[] = {0xC0, 0xFB, 0x96, 0xB8, 0xE2, 0xCA, 0x3C};
    HBRUSH brush = bytes_of(size);
    HGDIOBJ old = SelectObject(dc, brush);
    DWORD i;
    put(name);
    put(":\r\n");
    SetBrushOrgEx(dc, 3, 0, NULL);
    for (i = 0; i < (source != NULL ? sizeof sourced : sizeof patterned); i++) {
        const DWORD code = source != NULL ? sourced[i] : patterned[i];
        blank(bits, bytes, 0x36);
        if (source != NULL) {
            BitBlt(dc, 1, 0, 10, 1, source, 0, 0, code << 16);
        } else {
            PatBlt(dc, 1, 0, 10, 1, code << 16);
        }
        GdiFlush();
        put(" ");
        put_hex(code);
        words("", bits, (DWORD)(3 * bytes));
    }
    SelectObject(dc, old);
    DeleteObject(brush);
}

/* DC の ROP2 ごとに、図形を大きさ size の模様で負の位相から塗った行。 */
static void figures(const char *name, HDC dc, BYTE *bits, int bytes, int size) {
    HBRUSH brush = bytes_of(size);
    HGDIOBJ old = SelectObject(dc, brush);
    HGDIOBJ pen = SelectObject(dc, GetStockObject(8));
    int mode;
    put(name);
    put(":\r\n");
    SetBrushOrgEx(dc, 3, 0, NULL);
    for (mode = 1; mode <= 16; mode++) {
        blank(bits, bytes, 0x36);
        SetROP2(dc, mode);
        Rectangle(dc, 1, 0, 11, 3);
        GdiFlush();
        put(" ");
        put_hex((DWORD)mode);
        words("", bits, (DWORD)(3 * bytes));
    }
    SetROP2(dc, 13);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}

/* 色表が 16 色か 2 色の面 (bits は幅 WIDE の行) を、番号の並ぶ模様で負の位相から塗った行。 */
static void indexed(const char *name, HDC dc, BYTE *bits, DWORD bytes) {
    static const DWORD operations[] = {PATCOPY, PATINVERT, PATAND, 0x00FA0089u};
    int size;
    DWORD i;
    DWORD j;
    put(name);
    put(":\r\n");
    for (size = 1; size <= 9; size++) {
        HBRUSH brush = ramp(size, 0);
        HGDIOBJ old = SelectObject(dc, brush);
        put_hex((DWORD)size);
        put("\r\n");
        for (i = 0; i < 4; i++) {
            for (j = 1; j < 7; j++) {
                blank(bits, 1, operations[i] == PATAND ? 0xFF : 0);
                SetBrushOrgEx(dc, (int)j, 0, NULL);
                PatBlt(dc, 1, 0, 30, 1, operations[i]);
                GdiFlush();
                words(" row", bits, bytes / 4);
            }
        }
        SelectObject(dc, old);
        DeleteObject(brush);
    }
}

/* 模様を使う他の転送と図形を、大きさ size の模様で負の位相から描いた行。 */
static void others(const char *name, HDC dc, BYTE *bits, int bytes, int size, HDC source) {
    static const POINT corners[] = {{1, 0}, {11, 0}, {11, 5}, {1, 5}};
    static const BYTE white[80] = {
        0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
    };
    HBITMAP mask = CreateBitmap(16, 1, 1, 1, white);
    HBRUSH brush = bytes_of(size);
    HGDIOBJ old = SelectObject(dc, brush);
    HGDIOBJ pen = SelectObject(dc, GetStockObject(8));
    HRGN region = CreateRectRgn(1, 0, 11, 6);
    int i;
    put(name);
    put(":\r\n");
    SetBrushOrgEx(dc, 3, 0, NULL);
    SetStretchBltMode(dc, 3);
    for (i = 0; i < 9; i++) {
        DWORD answer = 0;
        blank(bits, bytes, 0x36);
        switch (i) {
        case 0:
            answer = StretchBlt(dc, 1, 0, 10, 1, source, 0, 0, 5, 1, 0x00C000CAu);
            break;
        case 1:
            answer = StretchBlt(dc, 1, 0, 10, 1, source, 0, 0, 5, 1, 0x00FB0A09u);
            break;
        case 2:
            answer = MaskBlt(dc, 1, 0, 10, 1, source, 0, 0, mask, 0, 0, 0xAAF00021u);
            break;
        case 3:
            answer = MaskBlt(dc, 1, 0, 10, 1, source, 0, 0, mask, 0, 0, 0xF0C000CAu);
            break;
        case 4:
            answer = MaskBlt(dc, 1, 0, 10, 1, source, 0, 0, NULL, 0, 0, 0xAAF00021u);
            break;
        case 5:
            answer = FrameRgn(dc, region, brush, 2, 2);
            break;
        case 6:
            answer = Polygon(dc, corners, 4);
            break;
        case 7:
            answer = StretchBlt(dc, 1, 0, 10, 1, source, 0, 0, 5, 1, PATCOPY);
            break;
        default:
            answer = RoundRect(dc, 1, 0, 12, 8, 4, 4);
            break;
        }
        GdiFlush();
        put(" ");
        put_hex((DWORD)i);
        put(" ");
        put_hex(answer);
        words("", bits, (DWORD)(3 * bytes));
        put("  third");
        words("", bits + 3 * ((WIDE * bytes + 3) & ~3), (DWORD)(3 * bytes));
    }
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(region);
    DeleteObject(brush);
    DeleteObject(mask);
}

void entry(void) {
    BYTE *bits32;
    BYTE *bits24;
    BYTE *bits16;
    BYTE *bits8;
    HDC dc32 = CreateCompatibleDC(NULL);
    HDC dc24 = CreateCompatibleDC(NULL);
    HDC dc16 = CreateCompatibleDC(NULL);
    HDC dc8 = CreateCompatibleDC(NULL);
    HDC device = CreateCompatibleDC(NULL);
    HDC screen = GetDC(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SelectObject(dc32, section(WIDE, TALL, 32, (void **)&bits32));
    SelectObject(dc24, section(WIDE, TALL, 24, (void **)&bits24));
    SelectObject(dc16, section(WIDE, TALL, 16, (void **)&bits16));
    SelectObject(dc8, section(WIDE, TALL, 8, (void **)&bits8));
    SelectObject(device, CreateCompatibleBitmap(screen, WIDE, TALL));
    ReleaseDC(NULL, screen);
    sweep("dib32.left1", dc32, NULL, bits32, 4, 0, 1, 30, PATCOPY);
    sweep("dib32.left0", dc32, NULL, bits32, 4, 0, 0, 30, PATCOPY);
    sweep("dib32.left5", dc32, NULL, bits32, 4, 0, 5, 30, PATCOPY);
    sweep("dib32.short", dc32, NULL, bits32, 4, 0, 1, 7, PATCOPY);
    sweep("dib24.left1", dc24, NULL, bits24, 3, 0, 1, 30, PATCOPY);
    sweep("dib16.left1", dc16, NULL, bits16, 2, 0, 1, 30, PATCOPY);
    sweep("dib8.left1", dc8, NULL, bits8, 1, 0, 1, 30, PATCOPY);
    sweep("device.left1", device, dc32, bits32, 4, 0, 1, 30, PATCOPY);
    sweep("dib32.down", dc32, NULL, bits32, 4, 1, 1, 30, PATCOPY);
    sweep("dib24.down", dc24, NULL, bits24, 3, 1, 1, 30, PATCOPY);
    sweep("and32", dc32, NULL, bits32, 4, 0, 1, 30, PATAND);
    sweep("and24", dc24, NULL, bits24, 3, 0, 1, 30, PATAND);
    sweep("and16", dc16, NULL, bits16, 2, 0, 1, 30, PATAND);
    sweep("and8", dc8, NULL, bits8, 1, 0, 1, 30, PATAND);
    sweep("and24.down", dc24, NULL, bits24, 3, 1, 1, 30, PATAND);
    sweep("invert24", dc24, NULL, bits24, 3, 0, 1, 30, PATINVERT);
    sweep("invert16", dc16, NULL, bits16, 2, 0, 1, 30, PATINVERT);
    sweep("invert8", dc8, NULL, bits8, 1, 0, 1, 30, PATINVERT);
    narrow("narrow32.1", dc32, bits32, 4, 1);
    narrow("narrow32.2", dc32, bits32, 4, 2);
    narrow("narrow32.3", dc32, bits32, 4, 3);
    narrow("narrow32.4", dc32, bits32, 4, 4);
    narrow("narrow24.1", dc24, bits24, 3, 1);
    narrow("narrow24.2", dc24, bits24, 3, 2);
    narrow("narrow24.3", dc24, bits24, 3, 3);
    narrow("narrow24.4", dc24, bits24, 3, 4);
    narrow("narrow16.3", dc16, bits16, 2, 3);
    narrow("narrow8.3", dc8, bits8, 1, 3);
    {
        BYTE *from;
        HDC source = CreateCompatibleDC(NULL);
        SelectObject(source, section(WIDE, 1, 24, (void **)&from));
        blank(bits24, 3, 0);
        for (int i = 0; i < 30; i++) {
            from[i] = (BYTE)(i * 37 + 11);
        }
        operations("operations.4", dc24, bits24, 3, 4, NULL);
        operations("operations.5", dc24, bits24, 3, 5, NULL);
        operations("operations.6", dc24, bits24, 3, 6, NULL);
        operations("operations16.5", dc16, bits16, 2, 5, NULL);
        operations("sourced.3", dc24, bits24, 3, 3, source);
        operations("sourced.4", dc24, bits24, 3, 4, source);
        operations("sourced.5", dc24, bits24, 3, 5, source);
        figures("figures.4", dc24, bits24, 3, 4);
        others("others.3", dc24, bits24, 3, 3, source);
        others("others.5", dc24, bits24, 3, 5, source);
        SelectObject(device, section(WIDE, TALL, 4, (void **)&from));
        indexed("indexed4", device, from, 20);
        SelectObject(device, section(WIDE, TALL, 1, (void **)&from));
        indexed("indexed1", device, from, 8);
    }
    ExitProcess(42);
}
