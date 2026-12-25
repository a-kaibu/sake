/*
 * できたパスを使う GDI の関数の規則: StrokePath・FillPath・StrokeAndFillPath・PathToRegion・SelectClipPath。
 *
 * 返り値の行は「名前=返り値 最後のエラー」、絵の行は「名前.行=黒の画素 他の色の画素」で、画素は左の端を上の
 * ビットにした 16 進の数。領域の行は「名前=GetRgnBox の答え 矩形の数 囲む矩形」と「名前.番号=矩形」。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT BOOL WINAPI CloseFigure(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, void *points, void *types, int count);
IMPORT BOOL WINAPI StrokePath(HDC dc);
IMPORT BOOL WINAPI FillPath(HDC dc);
IMPORT BOOL WINAPI StrokeAndFillPath(HDC dc);
IMPORT HRGN WINAPI PathToRegion(HDC dc);
IMPORT BOOL WINAPI SelectClipPath(HDC dc, int mode);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI Polyline(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Pie(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Chord(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Arc(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI ArcTo(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
IMPORT int WINAPI SetArcDirection(HDC dc, int direction);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI GetClipRgn(HDC dc, HRGN region);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *box);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD size, void *data);

#define SIDE 32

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

/* 「名前.名前=返り値 最後のエラー」。呼ぶ前に最後のエラーを 7777 にしておく (`ASK`)。 */
static void answer(const char *tag, const char *part, LONG value) {
    DWORD error = GetLastError();
    put(tag);
    put(part);
    put("=");
    dec(value);
    put(" ");
    dec((LONG)error);
    put("\r\n");
}

#define ASK(tag, part, call) (SetLastError(7777), answer(tag, part, (LONG)(call)))

static void clear(void) {
    int i;
    for (i = 0; i < SIDE * SIDE; i++) {
        pixels[i] = 0x00FFFFFFu;
    }
}

/* 何かの描かれた行の画素。 */
static void dump(const char *tag, const char *part) {
    int x;
    int y;
    for (y = 0; y < SIDE; y++) {
        DWORD black = 0;
        DWORD other = 0;
        for (x = 0; x < SIDE; x++) {
            DWORD at = pixels[(SIDE - 1 - y) * SIDE + x];
            black = black << 1 | (at == 0);
            other = other << 1 | (at != 0 && at != 0x00FFFFFFu);
        }
        if (black == 0 && other == 0) {
            continue;
        }
        put(tag);
        put(part);
        put(".");
        dec(y);
        put("=");
        put_hex(black);
        put(" ");
        put_hex(other);
        put("\r\n");
    }
}

static void rect(const RECT *at) {
    dec(at->left);
    put(" ");
    dec(at->top);
    put(" ");
    dec(at->right);
    put(" ");
    dec(at->bottom);
}

/* 領域の囲む矩形と矩形の並び。 */
static void region(const char *tag, const char *part, HRGN handle) {
    static DWORD data[8 + 4 * 256];
    RECT box = {0, 0, 0, 0};
    DWORD i;
    DWORD count = GetRegionData(handle, sizeof(data), data) == 0 ? 0 : data[2];
    int kind = GetRgnBox(handle, &box);
    put(tag);
    put(part);
    put("=");
    dec(kind);
    put(" ");
    dec((LONG)count);
    put(" ");
    rect(&box);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put(tag);
        put(part);
        put(".");
        dec((LONG)i);
        put("=");
        rect((const RECT *)(data + 8 + 4 * i));
        put("\r\n");
    }
}

/* 開いた折れ線。 */
static void wedge(HDC dc) {
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 25, 7);
    LineTo(dc, 9, 28);
}

/* 閉じた折れ線と開いた折れ線。重なる。 */
static void pair(HDC dc) {
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 25, 7);
    LineTo(dc, 9, 28);
    CloseFigure(dc);
    MoveToEx(dc, 30, 5, NULL);
    LineTo(dc, 5, 14);
    LineTo(dc, 28, 25);
}

/* 五角の星。塗り方で中が変わる。 */
static void star(HDC dc) {
    static const LONG points[10] = {16, 1, 25, 29, 1, 11, 31, 11, 7, 29};
    Polygon(dc, points, 5);
}

static void box(HDC dc) {
    Rectangle(dc, 4, 6, 27, 22);
}

static void oval(HDC dc) {
    Ellipse(dc, 3, 4, 29, 25);
}

static void corners(HDC dc) {
    RoundRect(dc, 3, 4, 29, 27, 11, 13);
}

static void slice(HDC dc) {
    Pie(dc, 2, 2, 30, 30, 31, 9, 9, 31);
}

/* 開いた曲線と、同じ側に重なる矩形。 */
static void wave(HDC dc) {
    static const LONG points[14] = {2, 16, 9, 1, 14, 31, 18, 15, 22, 0, 27, 20, 30, 28};
    PolyBezier(dc, points, 7);
    Rectangle(dc, 12, 9, 22, 20);
}

/* 高さの無い線だけの図形。 */
static void level(HDC dc) {
    static const LONG points[4] = {3, 9, 20, 9};
    Polyline(dc, points, 2);
}

static void nothing(HDC dc) {
    (void)dc;
}

typedef void (*Shape)(HDC dc);

typedef struct {
    const char *name;
    Shape draw;
} Named;

static const Named SHAPES[] = {
    {"wedge", wedge}, {"pair", pair}, {"star", star}, {"box", box}, {"oval", oval},
    {"corners", corners}, {"slice", slice}, {"wave", wave}, {"level", level}, {"nothing", nothing},
};

#define COUNT ((int)(sizeof(SHAPES) / sizeof(SHAPES[0])))

static void record(HDC dc, Shape draw) {
    BeginPath(dc);
    draw(dc);
    EndPath(dc);
    clear();
}

/* パスが無い、記録の途中、NULL の DC の答え。 */
static void refused(HDC dc, const char *tag) {
    HRGN made;
    ASK(tag, ".stroke", StrokePath(dc));
    ASK(tag, ".fill", FillPath(dc));
    ASK(tag, ".both", StrokeAndFillPath(dc));
    SetLastError(7777);
    made = PathToRegion(dc);
    answer(tag, ".region", made != NULL);
    ASK(tag, ".clip", SelectClipPath(dc, 5));
    ASK(tag, ".clip0", SelectClipPath(dc, 0));
    ASK(tag, ".clip6", SelectClipPath(dc, 6));
}

static void refusals(HDC dc) {
    refused(NULL, "null");
    refused(dc, "none");
    BeginPath(dc);
    wedge(dc);
    refused(dc, "open");
    ASK("open", ".end", EndPath(dc));
    ASK("open", ".kept", GetPath(dc, NULL, NULL, 0));
    AbortPath(dc);
}

/* `chosen` のビットの立つ図形の、三つの描き方の絵と、その後のパスと位置。 */
static void drawn(HDC dc, const char *kind, DWORD chosen) {
    int i;
    for (i = 0; i < COUNT; i++) {
        POINT at;
        if ((chosen >> i & 1) == 0) {
            continue;
        }
        put(kind);
        put("\r\n");
        MoveToEx(dc, 1, 1, NULL);
        record(dc, SHAPES[i].draw);
        ASK(SHAPES[i].name, ".stroke", StrokePath(dc));
        dump(SHAPES[i].name, ".stroke");
        ASK(SHAPES[i].name, ".stroke.after", GetPath(dc, NULL, NULL, 0));
        record(dc, SHAPES[i].draw);
        ASK(SHAPES[i].name, ".fill", FillPath(dc));
        dump(SHAPES[i].name, ".fill");
        ASK(SHAPES[i].name, ".fill.after", GetPath(dc, NULL, NULL, 0));
        record(dc, SHAPES[i].draw);
        ASK(SHAPES[i].name, ".both", StrokeAndFillPath(dc));
        dump(SHAPES[i].name, ".both");
        ASK(SHAPES[i].name, ".both.after", GetPath(dc, NULL, NULL, 0));
        GetCurrentPositionEx(dc, &at);
        ASK(SHAPES[i].name, ".x", at.x);
        ASK(SHAPES[i].name, ".y", at.y);
    }
}

/* 今のペンで記録した図形の点。 */
static void unframed(HDC dc, const char *kind) {
    static POINT points[64];
    static BYTE types[64];
    int i;
    int k;
    put(kind);
    put("\r\n");
    for (i = 3; i < 7; i++) {
        int count;
        record(dc, SHAPES[i].draw);
        count = GetPath(dc, points, types, 64);
        for (k = 0; k < count; k++) {
            put(SHAPES[i].name);
            put(".");
            dec(k);
            put("=");
            dec(points[k].x);
            put(" ");
            dec(points[k].y);
            put(" ");
            dec(types[k]);
            put("\r\n");
        }
        AbortPath(dc);
    }
}

/* 面に直に描く、枠の無い弧の図形。 */
static void direct(HDC dc, const char *kind) {
    POINT at;
    put(kind);
    put("\r\n");
    clear();
    ASK("pie", ".direct", Pie(dc, 2, 2, 30, 30, 31, 9, 9, 31));
    dump("pie", ".direct");
    clear();
    ASK("chord", ".direct", Chord(dc, 2, 2, 30, 30, 31, 9, 9, 31));
    dump("chord", ".direct");
    clear();
    ASK("arc", ".direct", Arc(dc, 2, 2, 30, 30, 31, 9, 9, 31));
    dump("arc", ".direct");
    ASK("arcto", ".direct", ArcTo(dc, 2, 2, 30, 30, 31, 9, 9, 31));
    GetCurrentPositionEx(dc, &at);
    ASK("arcto", ".x", at.x);
    ASK("arcto", ".y", at.y);
}

/* パスの領域。 */
static void regions(HDC dc, const char *kind) {
    int i;
    for (i = 0; i < COUNT; i++) {
        HRGN made;
        put(kind);
        put("\r\n");
        record(dc, SHAPES[i].draw);
        SetLastError(7777);
        made = PathToRegion(dc);
        answer(SHAPES[i].name, ".region", made != NULL);
        if (made != NULL) {
            region(SHAPES[i].name, ".region", made);
            DeleteObject(made);
        }
        ASK(SHAPES[i].name, ".region.after", GetPath(dc, NULL, NULL, 0));
    }
}

/* `mode` でパスを切り取りに合わせた後の、切り取りの領域と塗れる画素。 */
static void clipped(HDC dc, const char *tag, Shape draw, int mode) {
    HRGN copy = CreateRectRgn(0, 0, 0, 0);
    record(dc, draw);
    ASK(tag, "", SelectClipPath(dc, mode));
    ASK(tag, ".has", GetClipRgn(dc, copy));
    region(tag, ".clip", copy);
    PatBlt(dc, 0, 0, SIDE, SIDE, BLACKNESS);
    dump(tag, ".seen");
    ASK(tag, ".after", GetPath(dc, NULL, NULL, 0));
    AbortPath(dc);
    DeleteObject(copy);
}

static void clips(HDC dc) {
    static const char *const FRESH[7] = {"fresh0", "fresh1", "fresh2", "fresh3", "fresh4", "fresh5", "fresh6"};
    static const char *const HELD[7] = {"held0", "held1", "held2", "held3", "held4", "held5", "held6"};
    int mode;
    for (mode = 0; mode <= 6; mode++) {
        SelectClipRgn(dc, NULL);
        clipped(dc, FRESH[mode], wedge, mode);
        SelectClipRgn(dc, NULL);
        IntersectClipRect(dc, 5, 6, 20, 16);
        clipped(dc, HELD[mode], oval, mode);
    }
    SelectClipRgn(dc, NULL);
    IntersectClipRect(dc, 5, 6, 20, 16);
    clipped(dc, "empty", nothing, 5);
    clipped(dc, "flat", level, 5);
    SelectClipRgn(dc, NULL);
}

/* 記録と描画の間に変えた設定: 原点は効かず、塗り方とペンとブラシは描くときのもの。 */
static void between(HDC dc) {
    record(dc, star);
    SetViewportOrgEx(dc, 3, 2, NULL);
    SetPolyFillMode(dc, 2);
    ASK("between", ".both", StrokeAndFillPath(dc));
    SetPolyFillMode(dc, 1);
    SetViewportOrgEx(dc, 0, 0, NULL);
    dump("between", ".both");
    /* 破線の位相は、パスを描いた後の LineTo に続くか。 */
    clear();
    MoveToEx(dc, 1, 1, NULL);
    LineTo(dc, 12, 1);
    BeginPath(dc);
    Polyline(dc, "\2\0\0\0\5\0\0\0\15\0\0\0\5\0\0\0", 2);
    EndPath(dc);
    StrokePath(dc);
    LineTo(dc, 30, 1);
    dump("between", ".line");
    clear();
    MoveToEx(dc, 1, 1, NULL);
    LineTo(dc, 12, 1);
    MoveToEx(dc, 12, 1, NULL);
    record(dc, box);
    StrokeAndFillPath(dc);
    LineTo(dc, 30, 1);
    dump("between", ".moved");
}

void entry(void) {
    HDC dc;
    BYTE *bits = NULL;
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, dib32(SIDE, SIDE, &bits));
    line("setup", bits != NULL);
    pixels = (DWORD *)bits;
    refusals(dc);
    SelectObject(dc, CreateSolidBrush(0x000000FFu));
    drawn(dc, "solid", 0x3FFu);
    SetPolyFillMode(dc, 2);
    drawn(dc, "winding", 0x086u);
    regions(dc, "winding");
    SetPolyFillMode(dc, 1);
    regions(dc, "alternate");
    SetBkMode(dc, 1);
    SelectObject(dc, CreatePen(1, 1, 0));
    drawn(dc, "dash", 0x3FFu);
    between(dc);
    SelectObject(dc, GetStockObject(8));
    drawn(dc, "nopen", 0x07Au);
    unframed(dc, "unframed");
    direct(dc, "direct");
    SetArcDirection(dc, 2);
    unframed(dc, "unframed.cw");
    direct(dc, "direct.cw");
    SetArcDirection(dc, 1);
    SelectObject(dc, GetStockObject(7));
    SelectObject(dc, GetStockObject(5));
    drawn(dc, "hollow", 0x012u);
    SelectObject(dc, CreateSolidBrush(0x000000FFu));
    SetROP2(dc, 7);
    drawn(dc, "xor", 0x0B6u);
    SetROP2(dc, 13);
    clips(dc);
    ExitProcess(42);
}
