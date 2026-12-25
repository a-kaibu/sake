/*
 * GDI のパスの記録と問い合わせの規則: BeginPath・EndPath・AbortPath・CloseFigure・GetPath・FlattenPath・
 * SetMiterLimit・GetMiterLimit と、記録の途中の線と図形の関数・SaveDC。
 *
 * 返り値の行は「名前=返り値 最後のエラー」、点の行は「名前.番号=x y 型」。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT BOOL WINAPI CloseFigure(HDC dc);
IMPORT BOOL WINAPI FlattenPath(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, void *points, void *types, int count);
IMPORT BOOL WINAPI SetMiterLimit(HDC dc, float limit, float *old);
IMPORT BOOL WINAPI GetMiterLimit(HDC dc, float *out);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI Polyline(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI PolyPolyline(HDC dc, const void *points, const DWORD *counts, DWORD polylines);
IMPORT BOOL WINAPI PolyPolygon(HDC dc, const void *points, const int *counts, int polygons);
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Arc(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI ArcTo(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Chord(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Pie(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT int WINAPI SetArcDirection(HDC dc, int direction);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);

int _fltused = 1;

static BITMAPINFO256 info;
static DWORD *pixels;

static HBITMAP dib32(LONG width, LONG height, BYTE **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

/* 10 進の符号つきの数。 */
static void dec(LONG value) {
    char text[12];
    int at = 11;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10u);
        rest /= 10u;
    } while (rest != 0);
    if (value < 0) {
        text[--at] = '-';
    }
    put(text + at);
}

/* 「名前=返り値 最後のエラー」。呼ぶ前に最後のエラーを 7777 にしておく (`ASK`)。 */
static void answer(const char *tag, LONG value) {
    DWORD error = GetLastError();
    put(tag);
    put("=");
    dec(value);
    put(" ");
    dec((LONG)error);
    put("\r\n");
}

#define ASK(tag, call) (SetLastError(7777), answer(tag, (LONG)(call)))

/* できたパスの点を写す。 */
static void show(const char *tag, HDC dc) {
    static POINT points[64];
    static BYTE types[64];
    int i;
    int count = GetPath(dc, NULL, NULL, 0);
    put(tag);
    put("=");
    dec(count);
    put("\r\n");
    if (count > 64) {
        return;
    }
    count = GetPath(dc, points, types, 64);
    for (i = 0; i < count; i++) {
        put(tag);
        put(".");
        dec(i);
        put("=");
        dec(points[i].x);
        put(" ");
        dec(points[i].y);
        put(" ");
        dec(types[i]);
        put("\r\n");
    }
}

/* 記録を終えて、できたパスと位置を写す。 */
static void done(const char *tag, HDC dc) {
    POINT at;
    EndPath(dc);
    show(tag, dc);
    GetCurrentPositionEx(dc, &at);
    put(tag);
    put(".at=");
    dec(at.x);
    put(" ");
    dec(at.y);
    put("\r\n");
}

/* 記録を始め、(1,2) へ動かす。 */
static void start(HDC dc) {
    BeginPath(dc);
    MoveToEx(dc, 1, 2, NULL);
}

/* 記録を始め、(1,2) から (5,3) への線の続く図形を開いておく。 */
static void open(HDC dc) {
    start(dc);
    LineTo(dc, 5, 3);
}

/* 記録できるパスが無いときと、NULL の DC の答え。 */
static void order(HDC dc) {
    static POINT points[8];
    static BYTE types[8];
    ASK("none.getpath", GetPath(dc, NULL, NULL, 0));
    ASK("none.getpath8", GetPath(dc, points, types, 8));
    ASK("none.endpath", EndPath(dc));
    ASK("none.flatten", FlattenPath(dc));
    ASK("none.close", CloseFigure(dc));
    ASK("none.abort", AbortPath(dc));
    ASK("null.begin", BeginPath(NULL));
    ASK("null.endpath", EndPath(NULL));
    ASK("null.abort", AbortPath(NULL));
    ASK("null.close", CloseFigure(NULL));
    ASK("null.flatten", FlattenPath(NULL));
    ASK("null.getpath", GetPath(NULL, points, types, 8));

    ASK("open.begin", BeginPath(dc));
    ASK("open.moveto", MoveToEx(dc, 40, 40, NULL));
    ASK("open.lineto", LineTo(dc, 41, 41));
    ASK("open.getpath", GetPath(dc, NULL, NULL, 0));
    ASK("open.getpath8", GetPath(dc, points, types, 8));
    ASK("open.flatten", FlattenPath(dc));
    ASK("open.again", BeginPath(dc));
    ASK("open.end", EndPath(dc));
    show("open.again", dc);
    ASK("open.abort", AbortPath(dc));
    ASK("open.aborted", GetPath(dc, NULL, NULL, 0));

    /* 記録の途中の AbortPath の後は記録しない。 */
    open(dc);
    ASK("abort.open", AbortPath(dc));
    ASK("abort.end", EndPath(dc));

    /* EndPath の後の線は描かれ、パスは残る。BeginPath は前のパスを捨てる。 */
    open(dc);
    EndPath(dc);
    ASK("closed.end", EndPath(dc));
    ASK("closed.close", CloseFigure(dc));
    ASK("closed.lineto", LineTo(dc, 20, 3));
    show("closed", dc);
    ASK("closed.begin", BeginPath(dc));
    ASK("closed.getpath", GetPath(dc, NULL, NULL, 0));
    EndPath(dc);
    show("closed.empty", dc);
}

/* GetPath の数と出力先。 */
static void outputs(HDC dc) {
    static POINT points[8];
    static BYTE types[8];
    open(dc);
    LineTo(dc, 9, 9);
    EndPath(dc);
    ASK("get.short", GetPath(dc, points, types, 2));
    answer("get.short.x", points[0].x);
    answer("get.short.type", types[0]);
    ASK("get.exact", GetPath(dc, points, types, 3));
    ASK("get.negative", GetPath(dc, points, types, -1));
    points[0].x = 0;
    types[0] = 0;
    ASK("get.nopoints", GetPath(dc, NULL, types, 8));
    answer("get.nopoints.type", types[0]);
    ASK("get.notypes", GetPath(dc, points, NULL, 8));
    answer("get.notypes.x", points[0].x);
    ASK("get.badpoints", GetPath(dc, (void *)16, types, 8));
    ASK("get.zero", GetPath(dc, points, types, 0));
    /* 原点を動かすと、できたパスの論理の点も動く。 */
    SetViewportOrgEx(dc, 3, 5, NULL);
    show("get.shifted", dc);
    start(dc);
    LineTo(dc, 7, 8);
    SetViewportOrgEx(dc, 0, 0, NULL);
    LineTo(dc, 7, 8);
    done("get.moving", dc);
}

/* 線の関数の記録。 */
static void lines(HDC dc) {
    static LONG points[24] = {10, 11, 20, 12, 21, 30, 9, 28, 40, 41, 50, 42, 51, 60, 33, 34, 35, 36, 37, 38, 39, 44, 45, 46};
    static DWORD lines[2] = {2, 3};
    static int loops[2] = {3, 4};
    open(dc);
    MoveToEx(dc, 7, 7, NULL);
    done("move.last", dc);
    start(dc);
    MoveToEx(dc, 7, 7, NULL);
    LineTo(dc, 9, 9);
    LineTo(dc, 9, 9);
    MoveToEx(dc, 1, 1, NULL);
    MoveToEx(dc, 3, 3, NULL);
    LineTo(dc, 4, 4);
    done("moves", dc);
    MoveToEx(dc, 6, 6, NULL);
    BeginPath(dc);
    LineTo(dc, 8, 9);
    CloseFigure(dc);
    LineTo(dc, 1, 9);
    done("position", dc);
    BeginPath(dc);
    ASK("close.nothing", CloseFigure(dc));
    MoveToEx(dc, 2, 2, NULL);
    ASK("close.move", CloseFigure(dc));
    LineTo(dc, 5, 5);
    ASK("close.line", CloseFigure(dc));
    ASK("close.twice", CloseFigure(dc));
    done("close", dc);

    start(dc);
    ASK("polyline.one", Polyline(dc, points, 1));
    ASK("polyline.do", Polyline(dc, points, 3));
    LineTo(dc, 3, 3);
    done("polyline", dc);
    open(dc);
    Polyline(dc, points, 2);
    done("polyline.open", dc);
    start(dc);
    PolylineTo(dc, points, 3);
    done("polylineto", dc);
    start(dc);
    ASK("polygon.one", Polygon(dc, points, 1));
    Polygon(dc, points, 3);
    LineTo(dc, 3, 3);
    done("polygon", dc);
    open(dc);
    Polygon(dc, points, 2);
    done("polygon.two", dc);
    start(dc);
    PolyPolyline(dc, points, lines, 2);
    LineTo(dc, 3, 3);
    done("polypolyline", dc);
    start(dc);
    PolyPolygon(dc, points, loops, 2);
    done("polypolygon", dc);
    start(dc);
    PolyBezier(dc, points, 4);
    LineTo(dc, 3, 3);
    done("bezier", dc);
    open(dc);
    PolyBezier(dc, points, 7);
    done("bezier.open", dc);
    start(dc);
    PolyBezierTo(dc, points, 6);
    LineTo(dc, 3, 3);
    done("bezierto", dc);
    open(dc);
    CloseFigure(dc);
    PolyBezierTo(dc, points, 3);
    done("bezierto.closed", dc);
}

/* 図形の関数の記録。`way` は名前の頭。 */
static void shapes(HDC dc, const char *way) {
    put(way);
    put("\r\n");
    start(dc);
    Rectangle(dc, 22, 13, 2, 3);
    LineTo(dc, 3, 3);
    done("rect", dc);
    open(dc);
    Rectangle(dc, 2, 3, 3, 9);
    done("rect.thin", dc);
    open(dc);
    ASK("rect.none", Rectangle(dc, 2, 3, 2, 9));
    ASK("ellipse.none", Ellipse(dc, 2, 3, 9, 3));
    ASK("round.none", RoundRect(dc, 2, 3, 2, 9, 4, 4));
    ASK("arc.none", Arc(dc, 2, 3, 2, 9, 4, 4, 5, 5));
    ASK("arcto.none", ArcTo(dc, 2, 3, 2, 9, 4, 4, 5, 5));
    LineTo(dc, 3, 3);
    done("none", dc);
    start(dc);
    Ellipse(dc, 2, 2, 23, 19);
    LineTo(dc, 3, 3);
    done("ellipse", dc);
    open(dc);
    Ellipse(dc, 2, 2, 3, 4);
    done("ellipse.small", dc);
    start(dc);
    RoundRect(dc, 2, 2, 43, 29, 11, 8);
    done("round", dc);
    open(dc);
    RoundRect(dc, 2, 2, 43, 29, 0, 8);
    done("round.flat", dc);
    start(dc);
    RoundRect(dc, 2, 2, 23, 19, 90, 80);
    done("round.full", dc);
    start(dc);
    Arc(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    LineTo(dc, 3, 3);
    done("arc", dc);
    open(dc);
    Arc(dc, 4, 6, 41, 33, 50, 25, 60, 9);
    done("arc.wide", dc);
    start(dc);
    ArcTo(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    LineTo(dc, 3, 3);
    done("arcto", dc);
    open(dc);
    ArcTo(dc, 4, 6, 41, 33, 50, 9, 48, 7);
    done("arcto.open", dc);
    start(dc);
    Chord(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    done("chord", dc);
    open(dc);
    Pie(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    LineTo(dc, 3, 3);
    done("pie", dc);

    start(dc);
    Ellipse(dc, 2, 2, 23, 19);
    EndPath(dc);
    ASK("flatten.do", FlattenPath(dc));
    show("flatten", dc);
    start(dc);
    PolyBezierTo(dc, "\x10\0\0\0\x05\0\0\0\x18\0\0\0\x30\0\0\0\x03\0\0\0\x20\0\0\0", 3);
    LineTo(dc, 60, 60);
    EndPath(dc);
    FlattenPath(dc);
    show("flatten.open", dc);
}

/* SaveDC と RestoreDC をまたぐ記録。 */
static void saved(HDC dc) {
    open(dc);
    ASK("save.open", SaveDC(dc));
    LineTo(dc, 9, 9);
    ASK("save.restore", RestoreDC(dc, -1));
    LineTo(dc, 20, 20);
    done("save.recording", dc);
    AbortPath(dc);

    open(dc);
    SaveDC(dc);
    EndPath(dc);
    RestoreDC(dc, -1);
    ASK("save.ended", EndPath(dc));
    show("save.ended", dc);
    AbortPath(dc);

    open(dc);
    EndPath(dc);
    SaveDC(dc);
    AbortPath(dc);
    RestoreDC(dc, -1);
    show("save.closed", dc);
    SaveDC(dc);
    open(dc);
    LineTo(dc, 30, 30);
    EndPath(dc);
    RestoreDC(dc, -1);
    show("save.replaced", dc);
    AbortPath(dc);

    SaveDC(dc);
    open(dc);
    RestoreDC(dc, -1);
    ASK("save.begun", EndPath(dc));
    show("save.begun", dc);
    AbortPath(dc);
}

static DWORD bits_of(float value) {
    union {
        float number;
        DWORD bits;
    } both;
    both.number = value;
    return both.bits;
}

static float number_of(DWORD bits) {
    union {
        float number;
        DWORD bits;
    } both;
    both.bits = bits;
    return both.number;
}

static void limit(const char *tag, HDC dc, DWORD bits) {
    float old = -1.0f;
    float now = -1.0f;
    ASK(tag, SetMiterLimit(dc, number_of(bits), &old));
    line("  old", bits_of(old));
    GetMiterLimit(dc, &now);
    line("  now", bits_of(now));
}

/* 留め継ぎの限り。 */
static void miter(HDC dc) {
    float now = -1.0f;
    ASK("miter.get", GetMiterLimit(dc, &now));
    line("  now", bits_of(now));
    limit("miter.20", dc, 0x41A00000u);
    limit("miter.1", dc, 0x3F800000u);
    limit("miter.below1", dc, 0x3F7FFFFFu);
    limit("miter.0", dc, 0);
    limit("miter.negative", dc, 0xC1200000u);
    limit("miter.infinite", dc, 0x7F800000u);
    limit("miter.nan", dc, 0x7FC00000u);
    ASK("miter.3", SetMiterLimit(dc, 3.0f, NULL));
    GetMiterLimit(dc, &now);
    line("  now", bits_of(now));
    ASK("miter.nullget", GetMiterLimit(dc, NULL));
    ASK("miter.badget", GetMiterLimit(dc, (float *)16));
    ASK("miter.badset", SetMiterLimit(dc, 4.0f, (float *)16));
    GetMiterLimit(dc, &now);
    line("  now", bits_of(now));
    ASK("miter.nulldc", SetMiterLimit(NULL, 4.0f, NULL));
    ASK("miter.nulldc.low", SetMiterLimit(NULL, 0.0f, NULL));
    ASK("miter.nulldc.get", GetMiterLimit(NULL, &now));
    SaveDC(dc);
    SetMiterLimit(dc, 7.0f, NULL);
    RestoreDC(dc, -1);
    GetMiterLimit(dc, &now);
    line("miter.restored", bits_of(now));
}

static void dump(int x0, int y0, int x1, int y1, const char *tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put(tag);
        put(".");
        dec(y);
        put(" ");
        for (x = x0; x <= x1; x++) {
            DWORD at = pixels[(63 - y) * 64 + x];
            put(at == 0x00FFFFFFu ? "." : at == 0 ? "x" : "o");
        }
        put("\r\n");
    }
}

static void clear(void) {
    int i;
    for (i = 0; i < 64 * 64; i++) {
        pixels[i] = 0x00FFFFFFu;
    }
}

/* 記録の間に面は変わらず、記録の後の破線は、記録の間の MoveToEx で数え直しになるか。 */
static void untouched(HDC dc) {
    clear();
    MoveToEx(dc, 2, 2, NULL);
    LineTo(dc, 12, 2);
    BeginPath(dc);
    Rectangle(dc, 10, 10, 30, 30);
    LineTo(dc, 20, 40);
    EndPath(dc);
    LineTo(dc, 60, 40);
    dump(0, 0, 63, 41, "after.line");
    AbortPath(dc);
    clear();
    MoveToEx(dc, 2, 2, NULL);
    LineTo(dc, 12, 2);
    BeginPath(dc);
    MoveToEx(dc, 12, 2, NULL);
    EndPath(dc);
    LineTo(dc, 60, 2);
    dump(0, 2, 63, 2, "after.move");
    AbortPath(dc);
}

/* 時計回り (SetArcDirection) の図形の、破線の枠の始まりと向き。 */
static void clockwise(HDC dc) {
    clear();
    Rectangle(dc, 4, 4, 40, 20);
    dump(4, 4, 40, 20, "cw.rect");
    clear();
    Ellipse(dc, 4, 4, 41, 20);
    dump(4, 4, 41, 20, "cw.ellipse");
    clear();
    RoundRect(dc, 4, 4, 41, 24, 13, 9);
    dump(4, 4, 41, 24, "cw.round");
    clear();
    Arc(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    dump(4, 6, 41, 33, "cw.arc");
    clear();
    Chord(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    dump(4, 6, 41, 33, "cw.chord");
    clear();
    Pie(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    dump(4, 6, 41, 33, "cw.pie");
    clear();
    MoveToEx(dc, 2, 2, NULL);
    ArcTo(dc, 4, 6, 41, 33, 50, 9, 3, 25);
    LineTo(dc, 50, 50);
    dump(2, 2, 50, 50, "cw.arcto");
}

void entry(void) {
    HDC dc;
    BYTE *bits = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, dib32(64, 64, &bits));
    line("setup", bits != NULL);
    pixels = (DWORD *)bits;
    order(dc);
    outputs(dc);
    lines(dc);
    shapes(dc, "ccw");
    SetArcDirection(dc, 2);
    shapes(dc, "cw");
    AbortPath(dc);
    SetBkMode(dc, 1);
    SelectObject(dc, CreatePen(1, 1, 0));
    clockwise(dc);
    /* 実線でも、折れ線の向きは灯る画素を変えうる。 */
    SelectObject(dc, GetStockObject(7));
    put("solid\r\n");
    clockwise(dc);
    SetArcDirection(dc, 1);
    SelectObject(dc, CreatePen(1, 1, 0));
    SelectObject(dc, GetStockObject(5));
    untouched(dc);
    saved(dc);
    miter(dc);
    ExitProcess(42);
}
