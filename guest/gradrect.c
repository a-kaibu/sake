/*
 * GradientFill の矩形 (GRADIENT_FILL_RECT_H・RECT_V) と、直接の色の DIB (16・24・32 ビット) への三角形のシナリオ。
 *
 * 割り切れない歩みがちょうどの値を下回る位置と、16 ビットの面の並びの起点 (座標、切り抜き、原点、下から上の DIB) を見る。
 * 面は一行ずつ語で書き、乱数の図形は面の全ての語の要約 (FNV-1a) を書く。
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

IMPORT HRGN WINAPI CreateEllipticRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI GradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);

/* 幅は 4 の倍数にする。どの深さでも一行の語の数が整数になる。 */
#define WIDE 32
#define HIGH 16

typedef struct {
    BITMAPINFOHEADER header;
    DWORD masks[3];
} MASKED;

typedef struct {
    const char *name;
    WORD bits;
    BOOL bitfields;
    int height;
} SHAPE;

static HDC target;
static BYTE *drawn;
static DWORD row_bytes;
static DWORD seed = 0x2025u;

static DWORD next(DWORD below) {
    seed = seed * 214013u + 2531011u;
    return (seed >> 16 & 0x7FFFu) % below;
}

static void clear(void) {
    DWORD i;
    GdiFlush();
    for (i = 0; i < row_bytes * HIGH; i++) {
        drawn[i] = 0x5A;
    }
}

static void show(int rows) {
    int y;
    GdiFlush();
    for (y = 0; y < rows; y++) {
        words("  row", drawn + (DWORD)y * row_bytes, row_bytes / 4);
    }
}

static void summary(void) {
    DWORD i;
    DWORD hash = 2166136261u;
    GdiFlush();
    for (i = 0; i < row_bytes * HIGH; i++) {
        hash = (hash ^ drawn[i]) * 16777619u;
    }
    line("  hash", hash);
}

/* 4 行おきの行を語で書き、面の全体は要約で見る。 */
static void part(void) {
    int y;
    GdiFlush();
    for (y = 1; y < HIGH; y += 4) {
        words("  row", drawn + (DWORD)y * row_bytes, row_bytes / 4);
    }
    summary();
}

static void fill(const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode) {
    clear();
    ANSWER(" fill", GradientFill(target, vertices, count, mesh, meshes, mode));
}

static const DWORD pair[2] = {0, 1};
static const DWORD whole[3] = {0, 1, 2};

/* 赤は 3 分の 1 と 7 分の 1 の歩みがちょうどの値に当たる組、緑は下り、青は 16 ビットの並びの段の間。 */
static void ties(void) {
    static const LONG lengths[] = {1, 3, 5, 6, 7, 9, 10, 11, 12, 13, 15, 31};
    static VERTEX v[2] = {{0, 0, 0xFB00, 0xFF00, 0x0000, 0xFF00}, {0, 2, 0xFF00, 0x0000, 0x4000, 0x0300}};
    int i;
    for (i = 0; i < (int)(sizeof lengths / sizeof *lengths); i++) {
        v[1].x = lengths[i];
        line("length", (DWORD)lengths[i]);
        v[0].x = 0;
        v[1].y = 2;
        fill(v, 2, pair, 1, 0);
        show(1);
        v[0].x = lengths[i];
        v[1].x = 0;
        fill(v, 2, pair, 1, 0);
        show(1);
        v[0].x = 0;
        v[1].x = 3;
        v[1].y = lengths[i];
        fill(v, 2, pair, 1, 1);
        summary();
    }
}

static void flat(void) {
    static const WORD values[] = {0, 0x00FF, 0x0100, 0x07FF, 0x0800, 0x0C00, 0x7F80, 0x8400, 0xF800, 0xFB00, 0xFF00, 0xFFFF};
    static VERTEX v[2] = {{0, 0, 0, 0, 0, 0}, {8, 4, 0, 0, 0, 0}};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i++) {
        v[0].red = v[0].green = v[0].blue = v[0].alpha = values[i];
        v[1].red = v[1].green = v[1].blue = v[1].alpha = values[i];
        line("flat", values[i]);
        fill(v, 2, pair, 1, 0);
        show(2);
    }
}

static void random_vertices(VERTEX *vertices, int count, int spread) {
    int i;
    for (i = 0; i < count; i++) {
        vertices[i].x = (LONG)next((DWORD)(WIDE + 2 * spread)) - spread;
        vertices[i].y = (LONG)next((DWORD)(HIGH + 2 * spread)) - spread;
        vertices[i].red = (WORD)(next(0x8000u) * 2 + next(2));
        vertices[i].green = (WORD)(next(0x8000u) * 2 + next(2));
        vertices[i].blue = (WORD)(next(0x8000u) * 2 + next(2));
        vertices[i].alpha = (WORD)(next(0x8000u) * 2 + next(2));
    }
}

static void several(void) {
    static VERTEX v[3];
    int i;
    for (i = 0; i < 24; i++) {
        random_vertices(v, 3, i < 12 ? 0 : 30);
        words("random", v, 12);
        fill(v, 2, pair, 1, 0);
        summary();
        fill(v, 2, pair, 1, 1);
        summary();
        fill(v, 3, whole, 1, 2);
        summary();
    }
}

/* 切り抜きと原点を変えても、色の歩みは矩形の左上から、16 ビットの並びは面の左上から数える。 */
static void placed(void) {
    static const VERTEX v[3] = {{-5, -3, 0x1234, 0xFB00, 0x0000, 0}, {30, 13, 0xC345, 0x0100, 0x7F80, 0}, {2, 15, 0x8000, 0x8400, 0xFFFF, 0}};
    HRGN clip = CreateEllipticRgn(3, 1, 27, 14);
    DWORD mode;
    for (mode = 0; mode < 3; mode++) {
        line("placed", mode);
        SelectClipRgn(target, clip);
        fill(v, 3, mode == 2 ? whole : pair, 1, mode);
        part();
        SelectClipRgn(target, NULL);
        SetViewportOrgEx(target, 7, 3, NULL);
        fill(v, 3, mode == 2 ? whole : pair, 1, mode);
        part();
        SetViewportOrgEx(target, 0, 0, NULL);
    }
    DeleteObject(clip);
}

void entry(void) {
    static const SHAPE shapes[] = {
        {"32", 32, FALSE, -HIGH}, {"24", 24, FALSE, -HIGH}, {"555", 16, FALSE, -HIGH}, {"565", 16, TRUE, -HIGH}, {"565.bottom-up", 16, TRUE, HIGH},
    };
    static MASKED info;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    for (i = 0; i < (int)(sizeof shapes / sizeof *shapes); i++) {
        HBITMAP bitmap;
        info.header.size = 40;
        info.header.width = WIDE;
        info.header.height = shapes[i].height;
        info.header.planes = 1;
        info.header.bit_count = shapes[i].bits;
        info.header.compression = shapes[i].bitfields ? 3 : 0;
        info.masks[0] = 0xF800;
        info.masks[1] = 0x07E0;
        info.masks[2] = 0x001F;
        row_bytes = (DWORD)WIDE * shapes[i].bits / 8;
        bitmap = CreateDIBSection(NULL, (void *)&info, 0, (LPVOID *)&drawn, NULL, 0);
        SelectObject(target, bitmap);
        put("depth ");
        put(shapes[i].name);
        put("\r\n");
        ties();
        flat();
        placed();
        several();
    }
    ExitProcess(42);
}
