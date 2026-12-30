/*
 * msimg32 の縦断シナリオ (AlphaBlend・TransparentBlt・GradientFill)。
 *
 * 同じ引数の gdi32 の GdiAlphaBlend・GdiTransparentBlt・GdiGradientFill と、答え・最後のエラー・描いた画素を並べて書く。
 */
#include "answer.h"
#include "paint.h"

typedef struct {
    LONG x;
    LONG y;
    WORD red;
    WORD green;
    WORD blue;
    WORD alpha;
} VERTEX;

typedef BOOL(WINAPI *BLEND)(HDC, int, int, int, int, HDC, int, int, int, int, DWORD);
typedef BOOL(WINAPI *GRADIENT)(HDC, const VERTEX *, DWORD, const void *, DWORD, DWORD);

IMPORT HGDIOBJ WINAPI CreatePalette(const void *palette);
IMPORT HGDIOBJ WINAPI SelectPalette(HDC dc, HGDIOBJ palette, BOOL background);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI AlphaBlend(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD blend);
IMPORT BOOL WINAPI TransparentBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, UINT color);
IMPORT BOOL WINAPI GradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);
IMPORT BOOL WINAPI GdiAlphaBlend(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD blend);
IMPORT BOOL WINAPI GdiTransparentBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, UINT color);
IMPORT BOOL WINAPI GdiGradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);

#define SIDE 8
static HDC target;
static HDC source;
static DWORD *drawn;
static DWORD *read;

static HDC canvas(DWORD **bits) {
    static BITMAPINFO256 info;
    HDC dc = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = SIDE;
    info.header.height = -SIDE;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, (LPVOID *)bits, NULL, 0));
    return dc;
}

static HBITMAP section(WORD bits) {
    static BITMAPINFO256 info;
    LPVOID at;
    info.header.size = 40;
    info.header.width = SIDE;
    info.header.height = SIDE;
    info.header.planes = 1;
    info.header.bit_count = bits;
    return CreateDIBSection(NULL, &info, 0, &at, NULL, 0);
}

static void clear(void) {
    DWORD i;
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        drawn[i] = 0x00204060u + i;
        read[i] = (i % 3 == 0) ? 0x00FF00FFu : 0x80402010u + i * 0x00010203u;
    }
}

static void show(int rows) {
    int y;
    GdiFlush();
    for (y = 0; y < rows; y++) {
        words("  row", drawn + y * SIDE, SIDE);
    }
}

static void blend(const char *name, BLEND with, HDC to, const int *at, HDC from, DWORD last) {
    clear();
    ANSWER(name, with(to, at[0], at[1], at[2], at[3], from, at[4], at[5], at[6], at[7], last));
    show(5);
}

static void both(const char *name, int alpha, HDC to, const int *at, HDC from, DWORD last) {
    put(name);
    put(":\r\n");
    blend(" msimg32", alpha ? AlphaBlend : TransparentBlt, to, at, from, last);
    blend(" gdi32", alpha ? GdiAlphaBlend : GdiTransparentBlt, to, at, from, last);
}

static void gradient(const char *name, HDC to, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode) {
    static const GRADIENT with[] = {GradientFill, GdiGradientFill};
    int i;
    put(name);
    put(":\r\n");
    for (i = 0; i < 2; i++) {
        clear();
        ANSWER(i == 0 ? " msimg32" : " gdi32", with[i](to, vertices, count, mesh, meshes, mode));
        show(4);
    }
}

/* 面の種類ごとの転送: 転送先か転送元を他の形のビットマップの DC にして、結果を 32 ビットの DIB へ写して見せる。 */
static void surface(const char *name, HBITMAP bitmap) {
    static const int same[] = {1, 1, 6, 4, 0, 0, 6, 4};
    static const int grown[] = {0, 0, 8, 4, 1, 0, 3, 2};
    HDC dc = CreateCompatibleDC(NULL);
    HGDIOBJ old = SelectObject(dc, bitmap);
    int i;
    put(name);
    put(":\r\n");
    for (i = 0; i < 4; i++) {
        const int *at = i % 2 == 0 ? same : grown;
        const DWORD last = i < 2 ? 0x00800000u : 0x01C00000u;
        clear();
        BitBlt(dc, 0, 0, SIDE, SIDE, target, 0, 0, SRCCOPY);
        ANSWER(" onto", AlphaBlend(dc, at[0], at[1], at[2], at[3], source, at[4], at[5], at[6], at[7], last));
        BitBlt(target, 0, 0, SIDE, SIDE, dc, 0, 0, SRCCOPY);
        show(5);
        clear();
        BitBlt(dc, 0, 0, SIDE, SIDE, source, 0, 0, SRCCOPY);
        ANSWER(" from", AlphaBlend(target, at[0], at[1], at[2], at[3], dc, at[4], at[5], at[6], at[7], last));
        show(5);
    }
    for (i = 0; i < 2; i++) {
        const int *at = i == 0 ? same : grown;
        clear();
        BitBlt(dc, 0, 0, SIDE, SIDE, target, 0, 0, SRCCOPY);
        ANSWER(" key.onto", TransparentBlt(dc, at[0], at[1], at[2], at[3], source, at[4], at[5], at[6], at[7], 0x00FF00FFu));
        BitBlt(target, 0, 0, SIDE, SIDE, dc, 0, 0, SRCCOPY);
        show(5);
        clear();
        BitBlt(dc, 0, 0, SIDE, SIDE, source, 0, 0, SRCCOPY);
        ANSWER(" key.from", TransparentBlt(target, at[0], at[1], at[2], at[3], dc, at[4], at[5], at[6], at[7], 0x00FF00FFu));
        show(5);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

/* COLORREF の種類ごとの透明の色: 黒・パレットの色・印の色の画素を並べた行を写す。 */
static void keyed(const char *name, DWORD key) {
    static const DWORD colors[SIDE] = {0, 0x00800000u, 0x00000080u, 0x00FF00FFu, 0x00FFFFFFu, 0x00010203u, 0xFF000000u, 0x01FF00FFu};
    int i;
    clear();
    for (i = 0; i < SIDE; i++) {
        read[i] = colors[i];
    }
    ANSWER(name, TransparentBlt(target, 0, 0, SIDE, 1, source, 0, 0, SIDE, 1, key));
    show(1);
}

/* 転送先と転送元の原点と clip の扱い。 */
static void moved(void) {
    static const int same[] = {1, 1, 6, 4, 0, 0, 6, 4};
    static const DWORD pair[] = {0, 1};
    static const VERTEX corners[] = {{0, 0, 0xFF00, 0, 0x1000, 0}, {8, 4, 0, 0x8000, 0xFF00, 0}};
    HDC screen = GetDC(NULL);
    IntersectClipRect(target, 2, 0, 5, 3);
    both("alpha.clipped", 1, target, same, source, 0x00800000u);
    both("transparent.clipped", 0, target, same, source, 0x00FF00FFu);
    gradient("gradient.clipped", target, corners, 2, pair, 1, 0);
    SelectClipRgn(target, NULL);
    SetViewportOrgEx(target, -1, 1, NULL);
    both("alpha.target.moved", 1, target, same, source, 0x00800000u);
    both("transparent.target.moved", 0, target, same, source, 0x00FF00FFu);
    gradient("gradient.target.moved", target, corners, 2, pair, 1, 0);
    SetViewportOrgEx(target, 0, 0, NULL);
    SetViewportOrgEx(source, 2, 1, NULL);
    both("alpha.source.moved", 1, target, same, source, 0x00800000u);
    both("transparent.source.moved", 0, target, same, source, 0x00FF00FFu);
    SetViewportOrgEx(source, 0, 0, NULL);
    IntersectClipRect(source, 2, 1, 4, 3);
    both("alpha.source.clipped", 1, target, same, source, 0x00800000u);
    both("transparent.source.clipped", 0, target, same, source, 0x00FF00FFu);
    SelectClipRgn(source, NULL);
    surface("ddb", CreateCompatibleBitmap(screen, SIDE, SIDE));
    surface("dib24", section(24));
    surface("dib16", section(16));
    ReleaseDC(NULL, screen);
}

/* DC の無い呼び出しの答えと最後のエラー。 */
static void refused(const char *name, BOOL answer) {
    DWORD error = GetLastError();
    line(name, (DWORD)answer);
    line(" error", error);
}

static void without_dc(void) {
    BOOL answer;
    HDC memory = CreateCompatibleDC(NULL);
    SetLastError(1234);
    answer = AlphaBlend(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0x00FF0000u);
    refused("alpha", answer);
    SetLastError(1234);
    answer = TransparentBlt(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0);
    refused("transparent", answer);
    SetLastError(1234);
    answer = GradientFill(0, 0, 0, 0, 0, 0);
    refused("gradient", answer);
    SetLastError(1234);
    answer = GdiAlphaBlend(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0x00FF0000u);
    refused("gdi-alpha", answer);
    SetLastError(1234);
    answer = GdiTransparentBlt(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0);
    refused("gdi-transparent", answer);
    SetLastError(1234);
    answer = GdiGradientFill(0, 0, 0, 0, 0, 0);
    refused("gdi-gradient", answer);
    SetLastError(1234);
    answer = AlphaBlend(0, 0, 0, 1, 1, memory, 0, 0, 1, 1, 0x00FF0000u);
    refused("alpha-to-null", answer);
    SetLastError(1234);
    answer = AlphaBlend(memory, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0x00FF0000u);
    refused("alpha-from-null", answer);
    SetLastError(1234);
    answer = TransparentBlt(0, 0, 0, 1, 1, memory, 0, 0, 1, 1, 0);
    refused("transparent-to-null", answer);
    SetLastError(1234);
    answer = TransparentBlt(memory, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0);
    refused("transparent-from-null", answer);
    DeleteDC(memory);
}

void entry(void) {
    static const int same[] = {1, 1, 6, 4, 0, 0, 6, 4};
    static const int minus[] = {1, 1, 6, 4, -1, 0, 6, 4};
    static const int outside[] = {1, 1, 6, 4, 4, 0, 6, 4};
    static const int narrow[] = {1, 1, 6, 4, 6, 0, -6, 4};
    static const int nothing[] = {1, 1, 6, 4, 0, 0, 0, 4};
    static const int reversed[] = {7, 1, -6, 4, 0, 0, 6, 4};
    static const int beside[] = {5, -1, 6, 4, 0, 0, 6, 4};
    static const int empty[] = {1, 1, 0, 4, 0, 0, 6, 4};
    static const VERTEX corners[] = {{0, 0, 0xFF00, 0, 0x1000, 0}, {8, 4, 0, 0x8000, 0xFF00, 0}};
    static const DWORD pair[] = {0, 1};
    static const VERTEX turned[] = {{6, 4, 0xFF00, 0, 0x1000, 0x8000}, {-2, 1, 0, 0x8000, 0xFF00, 0}};
    static const DWORD far[] = {0, 3};
    static const DWORD beyond[] = {0, 2};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    without_dc();
    target = canvas(&drawn);
    source = canvas(&read);
    both("alpha.half", 1, target, same, source, 0x00800000u);
    both("alpha.pixel", 1, target, same, source, 0x01FF0000u);
    both("alpha.minus", 1, target, minus, source, 0x00800000u);
    both("alpha.outside", 1, target, outside, source, 0x00800000u);
    both("alpha.source.minus", 1, target, narrow, source, 0x00800000u);
    both("alpha.source.empty", 1, target, nothing, source, 0x00800000u);
    both("alpha.target.minus", 1, target, reversed, source, 0x00800000u);
    both("alpha.target.outside", 1, target, beside, source, 0x00800000u);
    both("alpha.flags", 1, target, same, source, 0x00800100u);
    both("alpha.format2", 1, target, same, source, 0x02800000u);
    both("alpha.empty", 1, target, empty, source, 0x00800000u);
    both("alpha.badop", 1, target, same, source, 0x00800001u);
    both("alpha.nulltarget", 1, NULL, same, source, 0x00800000u);
    both("alpha.nullsource", 1, target, same, NULL, 0x00800000u);
    both("transparent.same", 0, target, same, source, 0x00FF00FFu);
    both("transparent.empty", 0, target, empty, source, 0x00FF00FFu);
    both("transparent.outside", 0, target, outside, source, 0x00FF00FFu);
    both("transparent.source.minus", 0, target, narrow, source, 0x00FF00FFu);
    both("transparent.source.empty", 0, target, nothing, source, 0x00FF00FFu);
    both("transparent.target.minus", 0, target, reversed, source, 0x00FF00FFu);
    both("transparent.target.outside", 0, target, beside, source, 0x00FF00FFu);
    both("transparent.key.high", 0, target, same, source, 0x01FF00FFu);
    keyed("key.black", 0);
    keyed("key.entry0", 0x01000000u);
    keyed("key.entry1", 0x01000001u);
    keyed("key.entry19", 0x01000013u);
    keyed("key.entry20", 0x01000014u);
    keyed("key.entry.wide", 0x01FF0001u);
    keyed("key.rgb", 0x02FF00FFu);
    keyed("key.rgb.red", 0x02000080u);
    keyed("key.high3", 0x03FF00FFu);
    keyed("key.high4", 0x04FF00FFu);
    keyed("key.dib", 0x10FF00FFu);
    keyed("key.dib1", 0x10FF0001u);
    keyed("key.high80", 0x80FF00FFu);
    keyed("key.highff", 0xFFFF00FFu);
    {
        static const DWORD first[] = {0x00020300u, 0x00000000u, 0x00030201u};
        static const DWORD second[] = {0x00020300u, 0x00FF00FFu, 0x00FFFFFFu};
        HGDIOBJ of_target = CreatePalette(first);
        HGDIOBJ of_source = CreatePalette(second);
        SelectPalette(target, of_target, 0);
        keyed("key.palette.target0", 0x01000000u);
        keyed("key.palette.target1", 0x01000001u);
        keyed("key.palette.target2", 0x01000002u);
        SelectPalette(source, of_source, 0);
        keyed("key.palette.both0", 0x01000000u);
        keyed("key.palette.both1", 0x01000001u);
        SelectPalette(target, GetStockObject(15), 0);
        keyed("key.palette.source0", 0x01000000u);
        keyed("key.palette.source1", 0x01000001u);
        SelectPalette(source, GetStockObject(15), 0);
    }
    both("transparent.minus", 0, target, minus, source, 0x00FF00FFu);
    both("transparent.nulltarget", 0, NULL, same, source, 0x00FF00FFu);
    both("transparent.nullsource", 0, target, same, NULL, 0x00FF00FFu);
    gradient("gradient.horizontal", target, corners, 2, pair, 1, 0);
    gradient("gradient.vertical", target, corners, 2, pair, 1, 1);
    gradient("gradient.beyond", target, corners, 2, beyond, 1, 0);
    gradient("gradient.far", target, corners, 2, far, 1, 0);
    gradient("gradient.vertical.minus", target, turned, 2, pair, 1, 1);
    gradient("gradient.mode3", target, corners, 2, pair, 1, 3);
    gradient("gradient.none", target, corners, 2, pair, 0, 0);
    gradient("gradient.novertices", target, corners, 0, pair, 1, 0);
    gradient("gradient.nulldc", NULL, corners, 2, pair, 1, 0);
    moved();
    ExitProcess(42);
}
