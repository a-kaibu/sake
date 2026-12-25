/*
 * GDI の AngleArc の規則: 記録の途中の点と、面に引く線と、位置と、断る引数。
 *
 * 返り値の行は「名前=返り値 最後のエラー」、点の行は「名前.番号=x y 型」、絵の行は「名前.行=黒の画素 他の色の画素」で、
 * 画素は左の端を上のビットにした 16 進の数。出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI AngleArc(HDC dc, int x, int y, DWORD radius, float start, float sweep);
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, void *points, void *types, int count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT int WINAPI SetArcDirection(HDC dc, int direction);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);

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

/* 位置。 */
static void at(const char *tag, HDC dc) {
    POINT here = {-1, -1};
    GetCurrentPositionEx(dc, &here);
    put(tag);
    put(".at=");
    dec(here.x);
    put(" ");
    dec(here.y);
    put("\r\n");
}

/* できたパスの点を写す。 */
static void show(const char *tag, HDC dc) {
    static POINT points[128];
    static BYTE types[128];
    int i;
    int count = GetPath(dc, points, types, 128);
    ASK(tag, ".points", count);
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

typedef struct {
    const char *name;
    int x;
    int y;
    DWORD radius;
    float start;
    float sweep;
} Case;

static const Case CASES[] = {
    {"plain", 15, 16, 12, 30.0f, 100.0f},
    {"mirror", 15, 16, 12, 30.0f, -100.0f},
    {"quarter", 15, 16, 12, 0.0f, 90.0f},
    {"axis", 15, 16, 12, 270.0f, 180.0f},
    {"half", 15, 16, 12, 20.0f, 180.0f},
    {"across", 15, 16, 12, 350.0f, 60.0f},
    {"whole", 15, 16, 12, 45.0f, 360.0f},
    {"twice", 15, 16, 12, 10.0f, 765.0f},
    {"many", 15, 16, 12, 10.0f, 4000.0f},
    {"tiny", 15, 16, 12, 44.0f, 2.0f},
    {"far", 15, 16, 12, 3700.0f, 50.0f},
    {"still", 15, 16, 12, 70.0f, 0.0f},
    {"point", 15, 16, 0, 30.0f, 100.0f},
    {"one", 15, 16, 1, 30.0f, 300.0f},
};

static void recorded(HDC dc, const char *kind) {
    int i;
    for (i = 0; i < (int)(sizeof(CASES) / sizeof(CASES[0])); i++) {
        const Case *one = &CASES[i];
        put(kind);
        put("\r\n");
        BeginPath(dc);
        MoveToEx(dc, 2, 3, NULL);
        ASK(one->name, ".path", AngleArc(dc, one->x, one->y, one->radius, one->start, one->sweep));
        at(one->name, dc);
        LineTo(dc, 1, 30);
        EndPath(dc);
        show(one->name, dc);
        AbortPath(dc);
    }
}

static void drawn(HDC dc, const char *kind, int step) {
    int i;
    for (i = 0; i < (int)(sizeof(CASES) / sizeof(CASES[0])); i += step) {
        const Case *one = &CASES[i];
        put(kind);
        put("\r\n");
        clear();
        MoveToEx(dc, 2, 3, NULL);
        ASK(one->name, ".draw", AngleArc(dc, one->x, one->y, one->radius, one->start, one->sweep));
        at(one->name, dc);
        dump(one->name, ".draw");
        clear();
        LineTo(dc, 1, 30);
        dump(one->name, ".on");
    }
}

/* 断る引数と範囲の外。 */
static void odd(HDC dc) {
    static const Case ODD[] = {
        {"negative", 16, 16, (DWORD)-1, 0.0f, 90.0f}, {"lowest", 16, 16, 0x80000000u, 0.0f, 90.0f},
        {"huge", 16, 16, 0x7FFFFFFFu, 0.0f, 90.0f},   {"wide", 0, 0, 1u << 27, 0.0f, 90.0f},
        {"below", 0, 0, (1u << 27) - 1, 0.0f, 90.0f}, {"edge", 0x07FFFFF0, 0, 15, 0.0f, 90.0f},
        {"over", 0x07FFFFF0, 0, 16, 0.0f, 90.0f},     {"outside", 0x7FFFFFF0, 0, 4, 0.0f, 90.0f},
    };
    int i;
    ASK("null", ".path", AngleArc(NULL, 16, 16, 5, 0.0f, 90.0f));
    ASK("null", ".negative", AngleArc(NULL, 16, 16, (DWORD)-1, 0.0f, 90.0f));
    for (i = 0; i < (int)(sizeof(ODD) / sizeof(ODD[0])); i++) {
        const Case *one = &ODD[i];
        BeginPath(dc);
        MoveToEx(dc, 2, 3, NULL);
        ASK(one->name, ".path", AngleArc(dc, one->x, one->y, one->radius, one->start, one->sweep));
        at(one->name, dc);
        EndPath(dc);
        show(one->name, dc);
        AbortPath(dc);
        if (i > 2) {
            continue;
        }
        MoveToEx(dc, 2, 3, NULL);
        ASK(one->name, ".draw", AngleArc(dc, one->x, one->y, one->radius, one->start, one->sweep));
        at(one->name, dc);
    }
}

void entry(void) {
    HDC dc;
    BYTE *bits = NULL;
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, dib32(SIDE, SIDE, &bits));
    line("setup", bits != NULL);
    pixels = (DWORD *)bits;
    recorded(dc, "path");
    drawn(dc, "solid", 1);
    odd(dc);
    SetArcDirection(dc, 2);
    recorded(dc, "clockwise");
    SetArcDirection(dc, 1);
    SetViewportOrgEx(dc, 3, -2, NULL);
    recorded(dc, "shifted");
    drawn(dc, "shifted", 3);
    SetViewportOrgEx(dc, 0, 0, NULL);
    SetBkMode(dc, 1);
    SelectObject(dc, CreatePen(1, 1, 0));
    drawn(dc, "dash", 1);
    ExitProcess(42);
}
