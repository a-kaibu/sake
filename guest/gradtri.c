/*
 * GradientFill の三角形 (GRADIENT_FILL_TRIANGLE) のシナリオ。
 *
 * 小さい三角形は全ての画素を書く。乱数の三角形は、塗った画素の数と、面の全ての語の要約 (FNV-1a) を書く。
 * 要素の番号の検査と、潰れた三角形、続きの要素が塗られるかも見る。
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

typedef BOOL(WINAPI *GRADIENT)(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);

IMPORT HRGN WINAPI CreateEllipticRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI GradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);
IMPORT BOOL WINAPI GdiGradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);

#define WIDE 48
#define HIGH 40
#define UNTOUCHED 0x00204060u

static HDC target;
static DWORD *drawn;
static DWORD seed = 0x2025u;

static DWORD next(DWORD below) {
    seed = seed * 214013u + 2531011u;
    return (seed >> 16 & 0x7FFFu) % below;
}

static void clear(void) {
    DWORD i;
    GdiFlush();
    for (i = 0; i < WIDE * HIGH; i++) {
        drawn[i] = UNTOUCHED;
    }
}

static void summary(void) {
    DWORD i;
    DWORD hash = 2166136261u;
    DWORD painted = 0;
    GdiFlush();
    for (i = 0; i < WIDE * HIGH; i++) {
        painted += drawn[i] != UNTOUCHED;
        hash = (hash ^ drawn[i]) * 16777619u;
    }
    line("  painted", painted);
    line("  hash", hash);
}

static void show(int wide, int high) {
    int y;
    GdiFlush();
    for (y = 0; y < high; y++) {
        words("  row", drawn + y * WIDE, (DWORD)wide);
    }
}

static void fill(const char *name, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode) {
    static const GRADIENT with[] = {GradientFill, GdiGradientFill};
    int i;
    put(name);
    put(":\r\n");
    for (i = 0; i < 2; i++) {
        clear();
        ANSWER(i == 0 ? " msimg32" : " gdi32", with[i](target, vertices, count, mesh, meshes, mode));
        summary();
    }
}

static void small(const char *name, const VERTEX *vertices) {
    static const DWORD whole[3] = {0, 1, 2};
    fill(name, vertices, 3, whole, 1, 2);
    show(10, 8);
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
    static VERTEX v[8];
    static const DWORD whole[3] = {0, 1, 2};
    static const DWORD fan[9] = {0, 1, 2, 2, 3, 4, 5, 6, 7};
    int i;
    for (i = 0; i < 24; i++) {
        random_vertices(v, 3, 0);
        words("random", v, 12);
        ANSWER(" one", (clear(), GdiGradientFill(target, v, 3, whole, 1, 2)));
        summary();
    }
    for (i = 0; i < 12; i++) {
        random_vertices(v, 3, 40);
        words("outside", v, 12);
        ANSWER(" one", (clear(), GdiGradientFill(target, v, 3, whole, 1, 2)));
        summary();
    }
    for (i = 0; i < 4; i++) {
        random_vertices(v, 8, 8);
        fill("fan", v, 8, fan, 3, 2);
    }
}

static void meshes(void) {
    static const VERTEX v[7] = {
        {1, 1, 0xFFFF, 0, 0, 0x8000}, {20, 3, 0, 0xFFFF, 0, 0x4000}, {6, 18, 0, 0, 0xFFFF, 0xFFFF},
        {24, 20, 0x8000, 0x8000, 0, 0}, {30, 20, 0, 0x8000, 0x8000, 0}, {40, 20, 0x8000, 0, 0x8000, 0}, {30, 36, 0x1234, 0x5678, 0x9ABC, 0xDEF0},
    };
    static const DWORD equal[3] = {0, 1, 3};
    static const DWORD above[3] = {0, 1, 4};
    static const DWORD huge[3] = {0, 1, 0xFFFFFFFFu};
    static const DWORD same[3] = {1, 1, 1};
    static const DWORD line_first[6] = {3, 4, 5, 0, 1, 2};
    static const DWORD line_last[6] = {0, 1, 2, 3, 4, 5};
    static const DWORD equal_first[6] = {0, 1, 7, 0, 1, 2};
    static const DWORD above_first[6] = {0, 1, 8, 0, 1, 2};
    static const DWORD above_last[6] = {0, 1, 2, 0, 1, 8};
    static const DWORD pairs_above_first[4] = {0, 9, 1, 2};
    static const DWORD pairs_above_last[4] = {1, 2, 0, 9};
    HRGN clip = CreateEllipticRgn(4, 2, 28, 22);
    fill("index.equal", v, 3, equal, 1, 2);
    fill("index.above", v, 3, above, 1, 2);
    fill("index.huge", v, 3, huge, 1, 2);
    fill("index.same", v, 3, same, 1, 2);
    fill("flat.first", v, 7, line_first, 2, 2);
    fill("flat.last", v, 7, line_last, 2, 2);
    fill("flat.only", v, 7, line_first, 1, 2);
    fill("equal.first", v, 7, equal_first, 2, 2);
    fill("above.first", v, 7, above_first, 2, 2);
    fill("above.last", v, 7, above_last, 2, 2);
    fill("pairs.above.first", v, 7, pairs_above_first, 2, 0);
    fill("pairs.above.last", v, 7, pairs_above_last, 2, 0);
    fill("none", v, 7, line_last, 0, 2);
    SelectClipRgn(target, clip);
    fill("clipped", v, 7, line_last, 1, 2);
    SelectClipRgn(target, NULL);
    SetViewportOrgEx(target, 7, -5, NULL);
    fill("moved", v, 7, line_last, 1, 2);
    SetViewportOrgEx(target, 60, 0, NULL);
    fill("flat.outside", v, 7, line_first, 1, 2);
    SetViewportOrgEx(target, 0, 0, NULL);
}

static void mixed_lines(const VERTEX *leaning) {
    static const DWORD first[6] = {0, 1, 2, 3, 4, 5};
    static const DWORD last[6] = {3, 4, 5, 0, 1, 2};
    static const DWORD whole[3] = {0, 1, 2};
    static VERTEX v[6] = {{0}, {0}, {0}, {10, 10, 0xFFFF, 0, 0, 0}, {30, 12, 0, 0xFFFF, 0, 0}, {18, 30, 0, 0, 0xFFFF, 0}};
    HRGN off = CreateEllipticRgn(20, 20, 40, 38);
    HRGN beside = CreateEllipticRgn(5, 0, 9, 4);
    HRGN empty = CreateEllipticRgn(0, 0, 0, 0);
    int i;
    for (i = 0; i < 3; i++) {
        v[i] = leaning[i];
    }
    fill("line.first", v, 6, first, 2, 2);
    fill("line.last", v, 6, last, 2, 2);
    SelectClipRgn(target, off);
    fill("line.clipped", v, 6, whole, 1, 2);
    fill("line.clipped.first", v, 6, first, 2, 2);
    SelectClipRgn(target, beside);
    fill("line.beside", v, 6, whole, 1, 2);
    SelectClipRgn(target, empty);
    fill("line.empty", v, 6, whole, 1, 2);
    SelectClipRgn(target, NULL);
}

/* 大きな座標: 三つの頂点を、面の近くの点から 2 の冪だけ離す。 */
static void huge(void) {
    static const DWORD whole[3] = {0, 1, 2};
    static VERTEX v[3] = {{0, 0, 0xFFFF, 0, 0x1234, 0xFFFF}, {0, 0, 0, 0xFFFF, 0x5678, 0x8000}, {0, 0, 0x8000, 0x4000, 0xFFFF, 0}};
    int bits;
    for (bits = 14; bits < 31; bits++) {
        LONG far = (LONG)1 << bits;
        v[0].x = -far;
        v[0].y = -far;
        v[1].x = far;
        v[1].y = -far / 2;
        v[2].x = far / 4;
        v[2].y = far;
        line("huge", (DWORD)bits);
        fill(" all", v, 3, whole, 1, 2);
        v[0].x = 3;
        v[0].y = 2;
        v[1].x = far;
        v[1].y = 9;
        v[2].x = 5;
        v[2].y = 30;
        fill(" right", v, 3, whole, 1, 2);
        v[1].x = 40;
        v[1].y = far;
        fill(" down", v, 3, whole, 1, 2);
        v[0].x = far;
        v[0].y = 2;
        v[1].x = far;
        v[1].y = 9;
        fill(" two", v, 3, whole, 1, 2);
    }
}

static void selfless(void) {
    static const DWORD whole[3] = {0, 1, 2};
    static const VERTEX leaning[3] = {{0, 0, 0, 0, 0, 0}, {6, 6, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF}, {9, 9, 0, 0, 0, 0}};
    static const VERTEX upright[3] = {{5, 0, 0, 0, 0, 0}, {5, 6, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF}, {5, 9, 0, 0, 0, 0}};
    static const VERTEX above[3] = {{0, -9, 0, 0, 0, 0}, {6, -3, 0xFFFF, 0, 0, 0}, {9, 0, 0, 0, 0, 0}};
    static const VERTEX half[3] = {{-4, -4, 0, 0, 0, 0}, {6, 6, 0xFFFF, 0, 0, 0}, {9, 9, 0, 0, 0, 0}};
    static const VERTEX left[3] = {{-9, 1, 0, 0, 0, 0}, {-6, 6, 0xFFFF, 0, 0, 0}, {0, 9, 0, 0, 0, 0}};
    static const VERTEX big[3] = {{-30000, -30000, 0, 0, 0, 0}, {30000, -20000, 0xFFFF, 0, 0x7F80, 0}, {100, 30000, 0, 0xFFFF, 0, 0xFFFF}};
    fill("line.leaning", leaning, 3, whole, 1, 2);
    fill("line.upright", upright, 3, whole, 1, 2);
    fill("line.above", above, 3, whole, 1, 2);
    fill("line.half", half, 3, whole, 1, 2);
    fill("left", left, 3, whole, 1, 2);
    fill("big", big, 3, whole, 1, 2);
    mixed_lines(leaning);
    huge();
}

void entry(void) {
    static BITMAPINFO256 info;
    static const VERTEX down[3] = {{0, 0, 0xFFFF, 0, 0x1234, 0xFFFF}, {9, 0, 0, 0xFFFF, 0x5678, 0x8000}, {0, 7, 0x8000, 0x4000, 0xFFFF, 0}};
    static const VERTEX turned[3] = {{0, 7, 0x8000, 0x4000, 0xFFFF, 0}, {9, 0, 0, 0xFFFF, 0x5678, 0x8000}, {0, 0, 0xFFFF, 0, 0x1234, 0xFFFF}};
    static const VERTEX sharp[3] = {{4, 0, 0xFF00, 0xFF01, 0xFEFF, 0xFFFF}, {1, 3, 0xFF80, 0, 0xFFFF, 0xFFFF}, {9, 8, 0, 0xFFFF, 0xFFFF, 0xFFFF}};
    static const VERTEX white[3] = {{2, 1, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF}, {10, 4, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF}, {3, 8, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -HIGH;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(target, CreateDIBSection(NULL, &info, 0, (LPVOID *)&drawn, NULL, 0));
    small("down", down);
    small("turned", turned);
    small("sharp", sharp);
    small("white", white);
    selfless();
    meshes();
    several();
    ExitProcess(42);
}
