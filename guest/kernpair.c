/*
 * DrawTextW が字の組の詰めをかけるかを問うゲスト。書体・高さ・品質ごとに、語の GetTextExtentPoint32W の幅と DrawTextW の
 * DT_CALCRECT の幅と、TextOutW と DrawTextW で描いた絵の印を書く。後半は Segoe UI の 12 画素の ASCII の全ての組のうち、
 * 二つの幅が違う組を書く。
 */
#include "paint.h"
#include "number.h"

typedef unsigned short WCHAR;
typedef struct {
    int height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike, charset, out_precision, clip_precision, quality, pitch;
    WCHAR face[32];
} LogFont;
typedef struct {
    int cx, cy;
} Size;

IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LogFont *font);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, Size *size);
IMPORT int WINAPI DrawTextW(HDC dc, const WCHAR *text, int count, RECT *rect, UINT format);
IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

static const char *const FACES[] = {"Segoe UI", "Verdana", "Microsoft Sans Serif"};
static const char *const WORDS[] = {"Test", "AVAT", "To Yo", "LT r.", "ffi", "Docs"};

static void field(const char *name, int value) {
    put(name);
    number(value);
}

static int widen(const char *text, WCHAR *wide) {
    int n = 0;
    while (text[n] != 0) {
        wide[n] = (WCHAR)(unsigned char)text[n];
        n++;
    }
    wide[n] = 0;
    return n;
}

static int calc(HDC dc, const WCHAR *text, int n) {
    RECT rect = {0, 0, 0, 0};
    DrawTextW(dc, text, n, &rect, 0x0C40u);
    return (int)rect.right;
}

static int extent(HDC dc, const WCHAR *text, int n) {
    Size size = {0, 0};
    GetTextExtentPoint32W(dc, text, n, &size);
    return size.cx;
}

static void one(HDC dc, const char *face, int height, int quality) {
    static LogFont font;
    static WCHAR wide[64];
    HGDIOBJ made, old;
    int w;
    widen(face, font.face);
    font.height = height;
    font.weight = 400;
    font.charset = 1;
    font.quality = (unsigned char)quality;
    made = CreateFontIndirectW(&font);
    old = SelectObject(dc, made);
    put(face);
    field(" h=", height);
    field(" q=", quality);
    for (w = 0; w < 6; w++) {
        int n = widen(WORDS[w], wide);
        put(" [");
        put(WORDS[w]);
        field("] ", extent(dc, wide, n));
        field("/", calc(dc, wide, n));
    }
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(made);
}

static void pairs(HDC dc, int height, int quality) {
    static LogFont font;
    static WCHAR wide[3];
    HGDIOBJ made, old;
    int a, b, found = 0;
    widen("Segoe UI", font.face);
    font.height = height;
    font.weight = 400;
    font.charset = 1;
    font.quality = (unsigned char)quality;
    made = CreateFontIndirectW(&font);
    old = SelectObject(dc, made);
    field("pairs h=", height);
    field(" q=", quality);
    put("\r\n");
    for (a = 0x20; a < 0x7F; a++) {
        for (b = 0x20; b < 0x7F; b++) {
            int delta;
            wide[0] = (WCHAR)a;
            wide[1] = (WCHAR)b;
            delta = calc(dc, wide, 2) - extent(dc, wide, 2);
            if (delta != 0) {
                field("", a);
                field(",", b);
                field(":", delta);
                put(++found % 8 == 0 ? "\r\n" : " ");
            }
        }
    }
    field("\r\nfound=", found);
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    static const int HEIGHTS[] = {-11, -12, -13, -16, -24};
    static const int QUALITIES[] = {0, 5};
    HDC dc;
    int f, h, q;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), 8, 8));
    for (f = 0; f < 3; f++) {
        for (h = 0; h < 5; h++) {
            for (q = 0; q < 2; q++) {
                one(dc, FACES[f], HEIGHTS[h], QUALITIES[q]);
            }
        }
    }
    pairs(dc, -12, 5);
    pairs(dc, -24, 5);
    ExitProcess(42);
}
