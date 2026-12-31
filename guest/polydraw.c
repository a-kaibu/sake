/*
 * PolyDraw の答え。16x12 の面を地の色にしてから描き、返り値と最後のエラー、描いた面、後の現在の位置を書く。
 * パスの記録の中の PolyDraw は GetPath の点と種類を書く。画素は . 地、# ペン、b ブラシ、? それ以外。
 */
#include "answer.h"
#include "gdi.h"

IMPORT BOOL WINAPI PolyDraw(HDC dc, const POINT *points, const BYTE *types, int count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const POINT *points, DWORD count);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const POINT *points, DWORD count);
IMPORT BOOL WINAPI ArcTo(HDC dc, int left, int top, int right, int bottom, int x1, int y1, int x2, int y2);
IMPORT BOOL WINAPI Polyline(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, POINT *points, BYTE *types, int count);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);

#define WIDE 16
#define TALL 12
#define GROUND 0x00FFFFFFu
#define INK 0x00000000u
#define BACK 0x0000FF00u

#define CLOSE 1
#define LINE 2
#define BEZIER 4
#define MOVE 6

static BITMAPINFO256 info;
static HDC dc;
static DWORD *pixels;

static void reset(void) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        pixels[i] = GROUND;
    }
    MoveToEx(dc, 1, 10, NULL);
}

static void picture(void) {
    int x, y;
    POINT at;
    DWORD where[2];
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        char line[WIDE + 2];
        for (x = 0; x < WIDE; x++) {
            DWORD c = pixels[y * WIDE + x] & 0x00FFFFFFu;
            line[x] = c == GROUND ? '.' : c == INK ? '#' : c == BACK ? 'b' : '?';
        }
        line[WIDE] = ' ';
        line[WIDE + 1] = 0;
        put(line);
    }
    put("\r\n");
    MoveToEx(dc, 1, 10, &at);
    where[0] = (DWORD)at.x;
    where[1] = (DWORD)at.y;
    words(" at", where, 2);
}

static void draw(const char *name, const POINT *points, const BYTE *types, int count) {
    reset();
    ANSWER(name, PolyDraw(dc, points, types, count));
    picture();
}

static void points_of(void) {
    POINT got[16];
    BYTE kinds[16];
    int n, i;
    n = GetPath(dc, got, kinds, 16);
    ANSWER(" path", n);
    for (i = 0; i < n; i++) {
        DWORD triple[3];
        triple[0] = (DWORD)got[i].x;
        triple[1] = (DWORD)got[i].y;
        triple[2] = kinds[i];
        words(" point", triple, 3);
    }
}

static void record(const char *name, const POINT *points, const BYTE *types, int count) {
    reset();
    BeginPath(dc);
    ANSWER(name, PolyDraw(dc, points, types, count));
    EndPath(dc);
    points_of();
    picture();
}

static const POINT ZIG[4] = { { 4, 2 }, { 8, 8 }, { 12, 2 }, { 14, 9 } };
static const BYTE LINES[4] = { LINE, LINE, LINE, LINE };
static const BYTE CLOSED[4] = { LINE, LINE, LINE | CLOSE, LINE };
static const BYTE MOVES[4] = { LINE, MOVE, LINE, LINE | CLOSE };
static const BYTE MOVE_ONLY[4] = { MOVE, MOVE, MOVE, MOVE };
static const BYTE MOVE_CLOSE[4] = { MOVE, LINE, LINE | CLOSE, MOVE };
static const BYTE CLOSE_FIRST[4] = { MOVE | CLOSE, LINE, LINE, LINE };
static const BYTE BARE_CLOSE[4] = { LINE, CLOSE, LINE, LINE };
static const BYTE ZERO[4] = { LINE, 0, LINE, LINE };
static const BYTE HIGH[4] = { LINE, 8 | LINE, LINE, LINE };
static const BYTE SEVEN[4] = { LINE, 7, LINE, LINE };
static const BYTE THREE[4] = { LINE, 3, LINE, LINE };

static const POINT CURVE[7] = { { 2, 2 }, { 6, 0 }, { 9, 10 }, { 12, 5 }, { 13, 3 }, { 14, 8 }, { 8, 10 } };
static const BYTE CURVES[7] = { MOVE, BEZIER, BEZIER, BEZIER, BEZIER, BEZIER, BEZIER | CLOSE };
static const BYTE SHORT_CURVE[7] = { MOVE, BEZIER, BEZIER, LINE, LINE, LINE, LINE };
static const BYTE CLOSE_INSIDE[7] = { MOVE, BEZIER, BEZIER | CLOSE, BEZIER, LINE, LINE, LINE };
static const BYTE TAIL_CURVE[7] = { MOVE, LINE, LINE, LINE, LINE, BEZIER, BEZIER };

/* 閉じた後と Move の後に続ける線の始まりを見る。 */
static void after(const char *name, const BYTE *types) {
    reset();
    PolyDraw(dc, ZIG, types, 4);
    ANSWER(name, LineTo(dc, 2, 1));
    picture();
    reset();
    BeginPath(dc);
    PolyDraw(dc, ZIG, types, 4);
    LineTo(dc, 2, 1);
    EndPath(dc);
    points_of();
}

/* 点線 (3 画素ごと) の位相: 前の線から続くか、Move と閉じた後で数え直すか、後の線へ続くか。 */
static void phase(const char *name, const BYTE *types, int lead) {
    reset();
    if (lead) {
        MoveToEx(dc, 0, 11, NULL);
        LineTo(dc, lead, 11);
    }
    PolyDraw(dc, ZIG, types, 4);
    ANSWER(name, LineTo(dc, 0, 0));
    picture();
}

static void phases(void) {
    static const BYTE *const KINDS[4] = { LINES, CLOSED, MOVES, MOVE_CLOSE };
    static const char *const NAMES[8] = { "phase.lines", "phase.closed", "phase.moves", "phase.move.close",
                                          "led.lines", "led.closed", "led.moves", "led.move.close" };
    int i;
    for (i = 0; i < 4; i++) {
        phase(NAMES[i], KINDS[i], 0);
    }
    for (i = 0; i < 4; i++) {
        phase(NAMES[4 + i], KINDS[i], 4);
    }
}

/* 閉じて終えた PolyDraw の後に、位置から引くほかの関数がどこから引くか。origin は先に原点を動かす。 */
static void follow(const char *name, int kind, int origin) {
    static const BYTE ONE[1] = { LINE };
    static const POINT END[3] = { { 2, 1 }, { 2, 1 }, { 2, 1 } };
    reset();
    PolyDraw(dc, ZIG, MOVES, 4);
    if (origin) {
        SetViewportOrgEx(dc, 1, 0, NULL);
    }
    if (kind == 0) {
        ANSWER(name, LineTo(dc, 2, 1));
    } else if (kind == 1) {
        ANSWER(name, PolylineTo(dc, END, 1));
    } else if (kind == 2) {
        ANSWER(name, PolyBezierTo(dc, END, 3));
    } else if (kind == 3) {
        ANSWER(name, ArcTo(dc, 1, 1, 8, 8, 8, 4, 1, 4));
    } else {
        ANSWER(name, PolyDraw(dc, END, ONE, 1));
    }
    SetViewportOrgEx(dc, 0, 0, NULL);
    picture();
}

static void follows(void) {
    static const char *const NAMES[10] = { "follow.lineto", "follow.polylineto", "follow.bezierto", "follow.arcto", "follow.polydraw",
                                           "moved.lineto", "moved.polylineto", "moved.bezierto", "moved.arcto", "moved.polydraw" };
    int i;
    for (i = 0; i < 10; i++) {
        /* 原点を動かした後の ArcTo がどこから引くかは、この記録からは決まらないので、sake は断る。 */
        if (i == 8) {
            continue;
        }
        follow(NAMES[i], i % 5, i / 5);
    }
}

/* 不透明の点線が自分に重なる所: 一つの呼び出しの中で、消える画素が先に灯った画素を背景で塗るか。 */
static void overlap(void) {
    static const POINT LOOP[5] = { { 4, 2 }, { 8, 8 }, { 12, 2 }, { 1, 10 }, { 14, 9 } };
    static const POINT CROSS[4] = { { 1, 1 }, { 14, 10 }, { 14, 1 }, { 1, 10 } };
    static const POINT BACKWARD[3] = { { 1, 5 }, { 14, 5 }, { 1, 5 } };
    reset();
    ANSWER("overlap.polyline", Polyline(dc, LOOP, 5));
    picture();
    reset();
    ANSWER("overlap.polygon", Polygon(dc, LOOP, 4));
    picture();
    reset();
    ANSWER("overlap.cross", Polyline(dc, CROSS, 4));
    picture();
    reset();
    ANSWER("overlap.backward", Polyline(dc, BACKWARD, 3));
    picture();
    reset();
    ANSWER("overlap.polylineto", PolylineTo(dc, LOOP, 5));
    picture();
    reset();
    MoveToEx(dc, 1, 5, NULL);
    LineTo(dc, 14, 5);
    ANSWER("overlap.lineto", LineTo(dc, 1, 5));
    picture();
}

static void all(void) {
    draw("lines", ZIG, LINES, 4);
    draw("closed", ZIG, CLOSED, 4);
    draw("moves", ZIG, MOVES, 4);
    draw("move.only", ZIG, MOVE_ONLY, 4);
    draw("move.close", ZIG, MOVE_CLOSE, 4);
    draw("close.first", ZIG, CLOSE_FIRST, 4);
    draw("close.bare", ZIG, BARE_CLOSE, 4);
    draw("type.zero", ZIG, ZERO, 4);
    draw("type.high", ZIG, HIGH, 4);
    draw("type.seven", ZIG, SEVEN, 4);
    draw("type.three", ZIG, THREE, 4);
    draw("curves", CURVE, CURVES, 7);
    draw("curve.short", CURVE, SHORT_CURVE, 7);
    draw("curve.close.inside", CURVE, CLOSE_INSIDE, 7);
    draw("curve.tail", CURVE, TAIL_CURVE, 7);
}

void entry(void) {
    LPVOID at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -TALL;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, &at, NULL, 0));
    pixels = at;

    all();
    draw("count.zero", ZIG, LINES, 0);
    draw("count.negative", ZIG, LINES, -1);
    draw("points.null", NULL, LINES, 4);
    draw("types.null", ZIG, NULL, 4);
    reset();
    ANSWER("dc.null", PolyDraw(NULL, ZIG, LINES, 4));
    ANSWER("dc.brush", PolyDraw((HDC)GetStockObject(0), ZIG, LINES, 4));

    record("path.moves", ZIG, MOVES, 4);
    record("path.move.close", ZIG, MOVE_CLOSE, 4);
    record("path.move.only", ZIG, MOVE_ONLY, 4);
    record("path.curves", CURVE, CURVES, 7);
    record("path.bare", ZIG, LINES, 4);
    record("path.type.zero", ZIG, ZERO, 4);
    record("path.curve.short", CURVE, SHORT_CURVE, 7);

    after("after.closed", CLOSED);
    after("after.moves", MOVES);
    after("after.move.only", MOVE_ONLY);
    after("after.move.close", MOVE_CLOSE);

    follows();
    SelectObject(dc, CreatePen(0, 3, INK));
    put("follow.wide\r\n");
    follows();
    SelectObject(dc, CreatePen(2, 1, INK));
    put("follow.dotted\r\n");
    follows();

    put("dashed\r\n");
    SelectObject(dc, CreatePen(1, 1, INK));
    SetBkColor(dc, BACK);
    all();
    put("dashed.transparent\r\n");
    SetBkMode(dc, 1);
    all();
    SetBkMode(dc, 2);
    put("dotted\r\n");
    SelectObject(dc, CreatePen(2, 1, INK));
    phases();
    put("overlap.dotted\r\n");
    SelectObject(dc, GetStockObject(5));
    SelectObject(dc, CreatePen(2, 1, INK));
    overlap();
    put("overlap.dashed\r\n");
    SelectObject(dc, CreatePen(1, 1, INK));
    overlap();
    put("wide\r\n");
    SelectObject(dc, CreatePen(0, 3, INK));
    all();
    put("null\r\n");
    SelectObject(dc, CreatePen(5, 1, INK));
    draw("lines", ZIG, LINES, 4);
    ExitProcess(42);
}
