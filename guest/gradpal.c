/*
 * GradientFill を色表の DIB (1・4・8 ビット) と白黒のビットマップに描くシナリオ。
 *
 * 一色の 16x16 の矩形でしきい値の並びを、グラデーションの矩形と三角形で段と番号の引き当てを見る。面は一行ずつ語で書く。
 * 色表の逆引きの表に書かれないますの番号は Windows でも定まらないので、そのますを通らない色だけを描く。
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

IMPORT BOOL WINAPI GradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);
typedef HANDLE HPALETTE;
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);

IMPORT HPALETTE WINAPI CreateHalftonePalette(HDC dc);
IMPORT HPALETTE WINAPI SelectPalette(HDC dc, HPALETTE palette, BOOL background);

#define WIDE 32
#define HIGH 16

typedef struct {
    BITMAPINFOHEADER header;
    DWORD colors[256];
} INDEXED;

static HDC target;
static DWORD *drawn;
static DWORD row_words;

static void clear(void) {
    DWORD i;
    GdiFlush();
    for (i = 0; i < row_words * HIGH; i++) {
        drawn[i] = 0;
    }
}

static void show(void) {
    int y;
    GdiFlush();
    for (y = 0; y < HIGH; y++) {
        words("  row", drawn + (DWORD)y * row_words, row_words);
    }
}

static void fill(const VERTEX *vertices, DWORD count, const void *mesh, DWORD mode) {
    clear();
    ANSWER(" fill", GradientFill(target, vertices, count, mesh, 1, mode));
    show();
}

static const DWORD pair[2] = {0, 1};
static const DWORD whole[3] = {0, 1, 2};

/* 一色の矩形。`mask` は色を持つ成分 (赤 4・緑 2・青 1)。 */
static void flat(DWORD mask, DWORD value) {
    VERTEX v[2] = {{0, 0, 0, 0, 0, 0}, {WIDE, HIGH, 0, 0, 0, 0}};
    WORD color = (WORD)(value << 8);
    int i;
    for (i = 0; i < 2; i++) {
        v[i].red = mask & 4 ? color : 0;
        v[i].green = mask & 2 ? color : 0;
        v[i].blue = mask & 1 ? color : 0;
    }
    line("flat", mask << 8 | value);
    fill(v, 2, pair, 0);
}

static void flats(void) {
    static const DWORD values[] = {0, 1, 64, 126, 127, 128, 129, 160, 200, 253, 254, 255};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i++) {
        flat(7, values[i]);
    }
}

static void ramps(void) {
    static const VERTEX gray[3] = {{0, 0, 0, 0, 0, 0}, {WIDE, HIGH, 0xFF00, 0xFF00, 0xFF00, 0}, {3, HIGH, 0x8000, 0x8000, 0x8000, 0}};
    static const VERTEX tones[3] = {{1, 1, 0xFF00, 0, 0, 0}, {WIDE - 3, 2, 0, 0, 0xFF00, 0}, {7, HIGH - 1, 0xC000, 0, 0x4000, 0}};
    put("gray.across\r\n");
    fill(gray, 2, pair, 0);
    put("gray.down\r\n");
    fill(gray, 2, pair, 1);
    put("gray.triangle\r\n");
    fill(gray, 3, whole, 2);
    put("tones.across\r\n");
    fill(tones, 2, pair, 0);
    put("tones.triangle\r\n");
    fill(tones, 3, whole, 2);
}

/* 網かけの並びの起点は、原点を動かしても面の左上。 */
static void moved(void) {
    static const VERTEX v[2] = {{-3, -2, 0, 0, 0, 0}, {WIDE - 5, HIGH - 3, 0xFF00, 0xFF00, 0xFF00, 0}};
    SetViewportOrgEx(target, 5, 3, NULL);
    put("moved\r\n");
    fill(v, 2, pair, 0);
    SetViewportOrgEx(target, 0, 0, NULL);
}

static void surface(const char *name, const DWORD *colors, DWORD used, WORD bits, int height) {
    static INDEXED info;
    HBITMAP bitmap;
    DWORD i;
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    info.header.clr_used = used;
    for (i = 0; i < used; i++) {
        info.colors[i] = colors[i];
    }
    row_words = (DWORD)WIDE * bits / 32;
    bitmap = CreateDIBSection(NULL, (void *)&info, 0, (LPVOID *)&drawn, NULL, 0);
    SelectObject(target, bitmap);
    put("surface ");
    put(name);
    put("\r\n");
}

/* 白黒のビットマップを `start` で塗ってから一色かグラデーションを描き、32 ビットの DIB に写して読む。 */
static void on_plane(HDC view, const DWORD *seen, DWORD start, DWORD from, DWORD to) {
    VERTEX v[2] = {{0, 0, 0, 0, 0, 0}, {WIDE, HIGH, 0, 0, 0, 0}};
    int y;
    v[0].red = (WORD)(from >> 8 & 0xFF00);
    v[0].green = (WORD)(from & 0xFF00);
    v[0].blue = (WORD)(from << 8);
    v[1].red = (WORD)(to >> 8 & 0xFF00);
    v[1].green = (WORD)(to & 0xFF00);
    v[1].blue = (WORD)(to << 8);
    line("start", start == WHITENESS);
    line("from", from);
    line("to", to);
    PatBlt(target, 0, 0, WIDE, HIGH, start);
    ANSWER(" fill", GradientFill(target, v, 2, pair, 1, 0));
    ANSWER(" copy", BitBlt(view, 0, 0, WIDE, HIGH, target, 0, 0, SRCCOPY));
    GdiFlush();
    for (y = 0; y < HIGH; y += 5) {
        words("  row", seen + y, 1);
    }
}

static void triangle_on_plane(HDC view, const DWORD *seen, DWORD start) {
    static const VERTEX v[3] = {{0, 0, 0xFF00, 0xFF00, 0xFF00, 0}, {WIDE, 0, 0, 0, 0, 0}, {0, HIGH, 0xFF00, 0, 0, 0}};
    int y;
    line("triangle.start", start == WHITENESS);
    PatBlt(target, 0, 0, WIDE, HIGH, start);
    ANSWER(" fill", GradientFill(target, v, 3, whole, 1, 2));
    ANSWER(" copy", BitBlt(view, 0, 0, WIDE, HIGH, target, 0, 0, SRCCOPY));
    GdiFlush();
    for (y = 0; y < HIGH; y += 5) {
        words("  row", seen + y, 1);
    }
}

static void mono(void) {
    static const DWORD colors[] = {0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0x808080, 0xC0C0C0, 0xFEFEFE};
    static INDEXED info;
    static DWORD *seen;
    HDC view = CreateCompatibleDC(NULL);
    int i;
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -HIGH;
    info.header.planes = 1;
    info.header.bit_count = 1;
    info.header.clr_used = 2;
    info.colors[0] = 0;
    info.colors[1] = 0x00FFFFFF;
    SelectObject(view, CreateDIBSection(NULL, (void *)&info, 0, (LPVOID *)&seen, NULL, 0));
    SelectObject(target, CreateBitmap(WIDE, HIGH, 1, 1, NULL));
    put("surface mono\r\n");
    for (i = 0; i < (int)(sizeof colors / sizeof *colors); i++) {
        on_plane(view, seen, BLACKNESS, colors[i], colors[i]);
        on_plane(view, seen, WHITENESS, colors[i], colors[i]);
    }
    on_plane(view, seen, BLACKNESS, 0x000000, 0xFFFFFF);
    on_plane(view, seen, WHITENESS, 0x000000, 0xFFFFFF);
    on_plane(view, seen, BLACKNESS, 0xFF0000, 0x00FF00);
    triangle_on_plane(view, seen, BLACKNESS);
    triangle_on_plane(view, seen, WHITENESS);
}

void entry(void) {
    static const DWORD black_white[2] = {0, 0x00FFFFFF};
    static const DWORD white_black[2] = {0x00FFFFFF, 0};
    static const DWORD system16[16] = {
        0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xC0C0C0,
        0x808080, 0xFF0000, 0x00FF00, 0xFFFF00, 0x0000FF, 0xFF00FF, 0x00FFFF, 0xFFFFFF,
    };
    static DWORD cube[256];
    int i;
    HPALETTE halftone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    for (i = 0; i < 216; i++) {
        cube[i] = (DWORD)(i / 36 * 51) << 16 | (DWORD)(i / 6 % 6 * 51) << 8 | (DWORD)(i % 6 * 51);
    }
    for (i = 216; i < 256; i++) {
        cube[i] = (DWORD)(i - 216) * 0x060606u + 0x080808u;
    }
    surface("bw", black_white, 2, 1, -HIGH);
    flats();
    ramps();
    moved();
    surface("wb.bottom-up", white_black, 2, 1, HIGH);
    ramps();
    surface("system16", system16, 16, 4, -HIGH);
    flats();
    ramps();
    moved();
    surface("cube", cube, 256, 8, -HIGH);
    flats();
    ramps();
    moved();
    surface("cube.bottom-up", cube, 256, 8, HIGH);
    ramps();
    surface("cube.halftone", cube, 256, 8, -HIGH);
    halftone = CreateHalftonePalette(NULL);
    SelectPalette(target, halftone, FALSE);
    flats();
    ramps();
    mono();
    ExitProcess(42);
}
