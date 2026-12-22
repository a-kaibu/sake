/*
 * IDWriteFontFace::GetGlyphRunOutline が ID2D1SimplifiedGeometrySink へ渡す輪郭。MS Gothic・MS PGothic の普通の書体で確かめる。
 *
 * - sizes: 大きさごとの一つの字 (A・a・あ・一・空白・割り当てのない番号)。
 * - runs: 送り (NULL と渡した値)、ずらし、横倒し、右から左。
 * - errors: 数が 0、NULL の番号・出力先、誤りの大きさ、出力先の Close の有無。
 *
 * 座標は float のビットの並びで書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef struct {
    DWORD x;
    DWORD y;
} Point;
typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const DWORD *advances, const Point *offsets, DWORD count, BOOL sideways, BOOL right_to_left, void *sink);
typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *points, DWORD count, unsigned short *glyphs);

static const WCHAR NAMES[2][16] = {
    {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0},
    {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0},
};
static void *face;
static DWORD calls;

static void add_points(const Point *points, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex(points[i].x, 8);
        add(",");
        add_hex(points[i].y, 8);
        if (at > sizeof row - 64) {
            flush();
        }
    }
}
static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **got) {
    (void)self;
    add("  QueryInterface ");
    add_hex(iid->a, 8);
    flush();
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_add_ref(void *self) {
    (void)self;
    add("  AddRef");
    flush();
    return 2;
}
static DWORD WINAPI sink_release(void *self) {
    (void)self;
    add("  Release");
    flush();
    return 1;
}
static void WINAPI sink_fill(void *self, DWORD mode) {
    (void)self;
    calls++;
    add_field("  SetFillMode ", mode);
    add_field(" error=", GetLastError());
    flush();
}
static void WINAPI sink_flags(void *self, DWORD flags) {
    (void)self;
    calls++;
    add_field("  SetSegmentFlags ", flags);
    flush();
}
static void WINAPI sink_begin(void *self, DWORD x, DWORD y, DWORD begin) {
    Point point;
    (void)self;
    calls++;
    point.x = x;
    point.y = y;
    add_field("  BeginFigure ", begin);
    add_points(&point, 1);
    flush();
}
static void WINAPI sink_lines(void *self, const Point *points, DWORD count) {
    (void)self;
    calls++;
    add_field("  AddLines ", count);
    add_points(points, count);
    flush();
}
static void WINAPI sink_beziers(void *self, const Point *points, DWORD count) {
    (void)self;
    calls++;
    add_field("  AddBeziers ", count);
    add_points(points, 3 * count);
    flush();
}
static void WINAPI sink_end(void *self, DWORD end) {
    (void)self;
    calls++;
    add_field("  EndFigure ", end);
    flush();
}
static HRESULT WINAPI sink_close(void *self) {
    (void)self;
    calls++;
    add("  Close");
    flush();
    return 0;
}
static const void *const METHODS[] = {(const void *)sink_query, (const void *)sink_add_ref, (const void *)sink_release, (const void *)sink_fill, (const void *)sink_flags, (const void *)sink_begin, (const void *)sink_lines, (const void *)sink_beziers, (const void *)sink_end, (const void *)sink_close};
static const void *const *sink = METHODS;

/* 何も書かない受け手。 */
static void WINAPI quiet_one(void *self, DWORD value) {
    (void)self;
    (void)value;
}
static void WINAPI quiet_begin(void *self, Point start, DWORD begin) {
    (void)self;
    (void)start;
    (void)begin;
}
static void WINAPI quiet_points(void *self, const Point *points, DWORD count) {
    (void)self;
    (void)points;
    (void)count;
}
static const void *const QUIET_METHODS[] = {NULL, NULL, NULL, (const void *)quiet_one, (const void *)quiet_one, (const void *)quiet_begin, (const void *)quiet_points, (const void *)quiet_points, (const void *)quiet_one, NULL};
static const void *const *quiet = QUIET_METHODS;

static void outline(const char *name, DWORD em, const unsigned short *glyphs, const DWORD *advances, const Point *offsets, DWORD count, BOOL sideways, BOOL rtl, void *to) {
    HRESULT hr;
    calls = 0;
    add(name);
    add(" em=");
    add_hex(em, 8);
    flush();
    SetLastError(MARK);
    hr = SLOT(face, 14, OUTLINEFN)(face, em, glyphs, advances, offsets, count, sideways, rtl, to);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", GetLastError());
    add_field(" calls=", calls);
    flush();
}
static unsigned short of(DWORD point) {
    unsigned short glyph = 0;
    SLOT(face, 11, INDICESFN)(face, &point, 1, &glyph);
    return glyph;
}
static void null_sink(void) {
    unsigned short glyph = of(0x41);
    outline("null sink", 0x41800000u, &glyph, NULL, NULL, 1, 0, 0, NULL);
}
static void null_glyphs(void) { outline("null glyphs", 0x41800000u, NULL, NULL, NULL, 1, 0, 0, (void *)&sink); }

static void shapes(void) {
    static const DWORD POINTS[] = {0x41, 0x61, 0x69, 0x3042, 0x4E00, 0x20, 0xFFFF};
    static const DWORD SIZES[] = {F_ONE, 0x41400000u, 0x41480000u, 0x41800000u, 0x42c80000u, 0x43800000u};
    static const DWORD WRONG[] = {0u, F_NEG_ONE, F_NAN, F_INF};
    static const DWORD ADVANCES[3] = {0x41200000u, 0xc0a00000u, 0x3e99999au};
    static const Point OFFSETS[3] = {{0u, 0u}, {0x40000000u, 0x40400000u}, {0xbf000000u, 0x3dcccccdu}};
    unsigned short glyphs[3];
    unsigned short beyond = 0xFFFE;
    DWORD i, k;
    for (i = 0; i < COUNT(POINTS); i++) {
        unsigned short glyph = of(POINTS[i]);
        add_field("glyph ", glyph);
        flush();
        for (k = 0; k < COUNT(SIZES); k++) {
            outline("size", SIZES[k], &glyph, NULL, NULL, 1, 0, 0, (void *)&sink);
        }
    }
    glyphs[0] = of(0x69);
    glyphs[1] = of(0x4E00);
    glyphs[2] = of(0x2D);
    outline("run", 0x41800000u, glyphs, NULL, NULL, 3, 0, 0, (void *)&sink);
    outline("run advances", 0x41800000u, glyphs, ADVANCES, NULL, 3, 0, 0, (void *)&sink);
    outline("run offsets", 0x41800000u, glyphs, NULL, OFFSETS, 3, 0, 0, (void *)&sink);
    outline("run both", 0x41800000u, glyphs, ADVANCES, OFFSETS, 3, 0, 0, (void *)&sink);
    outline("run right", 0x41800000u, glyphs, NULL, NULL, 3, 0, 1, (void *)&sink);
    outline("run right both", 0x41800000u, glyphs, ADVANCES, OFFSETS, 3, 0, 1, (void *)&sink);
    outline("run side", 0x41800000u, glyphs, NULL, NULL, 3, 1, 0, (void *)&sink);
    outline("run side both", 0x41800000u, glyphs, ADVANCES, OFFSETS, 3, 1, 0, (void *)&sink);
    outline("run side right both", 0x41800000u, glyphs, ADVANCES, OFFSETS, 3, 1, 1, (void *)&sink);
    outline("none", 0x41800000u, glyphs, NULL, NULL, 0, 0, 0, (void *)&sink);
    outline("none null", 0x41800000u, NULL, NULL, NULL, 0, 0, 0, (void *)&sink);
    outline("beyond", 0x41800000u, &beyond, NULL, NULL, 1, 0, 0, (void *)&sink);
    for (i = 0; i < COUNT(WRONG); i++) {
        outline("wrong", WRONG[i], glyphs, NULL, NULL, 1, 0, 0, (void *)&sink);
    }
    guarded("null sink", null_sink);
    at = 0;
    guarded("null glyphs", null_glyphs);
    at = 0;
}

void entry(void) {
    DWORD which;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwoutline");
    for (which = 0; which < 2; which++) {
        void *family = NULL;
        void *font = NULL;
        DWORD index = 0;
        BOOL exists = 0;
        SLOT(collection, 5, FINDFN)(collection, NAMES[which], &index, &exists);
        SLOT(collection, 4, ATFN)(collection, index, &family);
        SLOT(family, 5, ATFN)(family, 0, &font);
        SLOT(font, 13, OUTFN)(font, &face);
        add_field("face ", which);
        flush();
        if (which > 0) {
            /* 二つ目の書体の初めの読み込みが最後のエラーを 0 にするかは、日本語版 Windows 11 では動かすたびに変わる。測る前に済ませる。 */
            unsigned short glyph = of(0x41);
            SLOT(face, 14, OUTLINEFN)(face, F_ONE, &glyph, NULL, NULL, 1, 0, 0, (void *)&quiet);
        }
        shapes();
        release(face);
        release(font);
        release(family);
    }
    put("dwoutline: done\r\n");
    ExitProcess(42);
}
