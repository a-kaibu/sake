/*
 * 回転や傾けのある世界の変換の下の PatBlt と、負の幅か高さの PatBlt と BitBlt がどの画素を塗るかを書く。
 *
 * 「印=返り値 行ごとの変わった画素」。行は上から 24 行で、一番左の画素が一番下のビット。「値.印=返り値 全ての画素の値の要約」。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const void *xform);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);

#define SIDE 24
#define BLACK_ROP 0x00000042u
#define PATCOPY_ROP 0x00F00021u
#define PATINVERT_ROP 0x005A0049u
#define DSTINVERT_ROP 0x00550009u

static BITMAPINFO256 info;

static const float worlds[][6] = {
    {0.0f, 1.0f, -1.0f, 0.0f, 20.0f, 1.0f},  {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.25f, 1.5f}, {1.0f, 0.0f, 0.5f, 1.0f, 2.0f, 3.0f},
    {1.0f, 0.5f, 0.0f, 1.0f, 6.0f, 4.0f},    {1.7f, 0.3f, -0.4f, 1.9f, 5.0f, 1.0f},              {-1.0f, 0.0f, 0.0f, 1.0f, 20.0f, 3.0f},
    {1.5f, 0.0f, 0.0f, 0.5f, 1.0f, 2.0f},    {1.0f, 0.0f, 0.0f, 1.0f, 3.3f, 4.6f},               {-1.0f, 0.0f, 0.0f, -1.0f, 21.5f, 20.5f},
    {0.7f, -0.7f, 0.7f, 0.7f, 2.7f, 12.4f},  {0.1f, 1.3f, 1.2f, 0.05f, 1.0f, 3.0f},              {1.0f, 1.0f, -1.0f, 1.0f, 12.0f, 2.0f},
};

/* x、y、幅、高さ。 */
static const int boxes[][4] = {{2, 2, 7, 5}, {8, 9, -5, -4}, {3, 3, 1, 1}, {4, 4, 0, 5}, {6, 3, 5, -3}, {1, 7, -4, 6}};

static HBITMAP dib(LONG width, LONG height, DWORD **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

static DWORD *pixels;

/* 画素の番号で決まる、0 でない色。 */
static DWORD ground(DWORD at, DWORD salt) {
    return (((at + 1u) * 0x9E3779B1u + salt) & 0x00FFFFFFu) | 0x00010101u;
}

static void reset(DWORD *bits, DWORD salt) {
    DWORD i;
    for (i = 0; i < SIDE * SIDE; i++) {
        bits[i] = ground(i, salt);
    }
}

static void put_tag(const char *kind, DWORD a, DWORD b, DWORD c, DWORD d) {
    put(kind);
    put(".");
    put_hex(a);
    put(".");
    put_hex(b);
    put(".");
    put_hex(c);
    put(".");
    put_hex(d);
    put("=");
}

static void shape(BOOL ok) {
    DWORD y;
    DWORD x;
    put_hex((DWORD)ok);
    for (y = 0; y < SIDE; y++) {
        DWORD row = 0;
        for (x = 0; x < SIDE; x++) {
            if ((pixels[y * SIDE + x] & 0x00FFFFFFu) != ground(y * SIDE + x, 0)) {
                row |= 1u << x;
            }
        }
        put(" ");
        put_hex(row);
    }
    put("\r\n");
}

static void digest(BOOL ok) {
    DWORD hash = 0x811C9DC5u;
    DWORD i;
    for (i = 0; i < SIDE * SIDE; i++) {
        hash = (hash ^ (pixels[i] & 0x00FFFFFFu)) * 0x01000193u;
    }
    put_hex((DWORD)ok);
    put(" ");
    put_hex(hash);
    put("\r\n");
}

/* 世界の変換 `world` の新しい DC。`mode` が 1 なら、変換を残したまま GM_COMPATIBLE に戻す。 */
static HDC turned(HBITMAP bitmap, DWORD world, int mode) {
    HDC dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bitmap);
    SetGraphicsMode(dc, 2);
    SetWorldTransform(dc, worlds[world]);
    SetGraphicsMode(dc, mode);
    return dc;
}

static void turned_shapes(HBITMAP bitmap) {
    DWORD world;
    DWORD box;
    int mode;
    for (mode = 2; mode > 0; mode--) {
        for (world = 0; world < sizeof(worlds) / sizeof(worlds[0]); world++) {
            for (box = 0; box < sizeof(boxes) / sizeof(boxes[0]); box++) {
                HDC dc = turned(bitmap, world, mode);
                const int *b = boxes[box];
                BOOL ok;
                reset(pixels, 0);
                ok = PatBlt(dc, b[0], b[1], b[2], b[3], BLACK_ROP);
                put_tag("shape", (DWORD)mode, world, box, 0);
                shape(ok);
                DeleteDC(dc);
            }
        }
    }
}

static void turned_values(HBITMAP bitmap) {
    static const DWORD rops[] = {PATCOPY_ROP, PATINVERT_ROP, DSTINVERT_ROP, 0x000500A9u};
    DWORD *cells;
    HBITMAP tile = dib(5, 3, &cells);
    HBRUSH brushes[3];
    DWORD world;
    DWORD brush;
    DWORD rop;
    DWORD i;
    for (i = 0; i < 15; i++) {
        cells[i] = ground(i, 0x00123456u);
    }
    brushes[0] = CreateSolidBrush(0x00336699u);
    brushes[1] = CreateHatchBrush(3, 0x000000FFu);
    brushes[2] = CreatePatternBrush(tile);
    for (world = 0; world < 5; world++) {
        for (brush = 0; brush < 3; brush++) {
            for (rop = 0; rop < 4; rop++) {
                HDC dc = turned(bitmap, world, 2);
                HGDIOBJ old = SelectObject(dc, brushes[brush]);
                BOOL ok;
                reset(pixels, 0);
                ok = PatBlt(dc, 2, 2, 9, 6, rops[rop]);
                put_tag("value", world, brush, rop, 0);
                digest(ok);
                SelectObject(dc, old);
                DeleteDC(dc);
            }
        }
    }
    for (i = 0; i < 3; i++) {
        DeleteObject(brushes[i]);
    }
    DeleteObject(tile);
}

/* 負の幅か高さ。x、y、幅、高さ、転送元の x、y。 */
static const int turns[][6] = {
    {10, 9, -6, 4, 12, 3},  {10, 9, 6, -4, 5, 8},    {10, 9, -6, -4, 12, 8}, {3, 2, -8, 5, 9, 4},   {20, 22, 9, -30, 1, 20}, {10, 9, -6, 4, 3, 3},
    {10, 9, 5, -4, 21, 2},  {10, 9, -6, 0, 12, 3},   {0, 0, -1, -1, 1, 1},   {24, 24, -24, -24, 24, 24}, {0x7FFFFFF0, 3, 0x20, 4, 0, 0}, {-0x7FFFFFF0, 3, -0x20, 4, 0, 0},
};

static void negatives(HBITMAP bitmap) {
    static const DWORD rops[] = {0x00CC0020u, 0x00EE0086u, 0x00550009u};
    DWORD *other;
    HBITMAP second = dib(SIDE, SIDE, &other);
    HDC dc = CreateCompatibleDC(NULL);
    HDC source = CreateCompatibleDC(NULL);
    DWORD i;
    DWORD rop;
    DWORD org;
    SelectObject(dc, bitmap);
    SelectObject(source, second);
    reset(other, 0x00654321u);
    for (org = 0; org < 2; org++) {
        SetViewportOrgEx(dc, org ? 2 : 0, org ? -1 : 0, NULL);
        SetViewportOrgEx(source, org ? -1 : 0, org ? 1 : 0, NULL);
        for (i = 0; i < sizeof(turns) / sizeof(turns[0]); i++) {
            const int *t = turns[i];
            BOOL ok;
            reset(pixels, 0);
            ok = PatBlt(dc, t[0], t[1], t[2], t[3], BLACK_ROP);
            put_tag("patblt", org, i, 0, 0);
            shape(ok);
            for (rop = 0; rop < 3; rop++) {
                reset(pixels, 0);
                ok = BitBlt(dc, t[0], t[1], t[2], t[3], source, t[4], t[5], rops[rop]);
                put_tag("bitblt", org, i, rop, 0);
                shape(ok);
                put_tag("copied", org, i, rop, 0);
                digest(ok);
            }
            reset(pixels, 0);
            ok = BitBlt(dc, t[0], t[1], t[2], t[3], dc, t[4], t[5], rops[0]);
            put_tag("itself", org, i, 0, 0);
            digest(ok);
        }
    }
    DeleteDC(source);
    DeleteDC(dc);
    DeleteObject(second);
}

void entry(void) {
    HBITMAP bitmap;
    out = GetStdHandle((DWORD)-11);
    bitmap = dib(SIDE, SIDE, &pixels);
    turned_shapes(bitmap);
    turned_values(bitmap);
    negatives(bitmap);
    DeleteObject(bitmap);
    put("patworld: end\r\n");
    ExitProcess(42);
}
