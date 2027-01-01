/*
 * DrawTextW の字の組の詰めの境目を問うゲスト。半分の画素になる組、& の印や改行やタブをまたぐ組、ASCII でない字の組、
 * 字の間隔を替えた DC、太字と斜体、折り返しの、GetTextExtentPoint32W の幅と DrawTextW の長方形を書く。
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

static int extent(HDC dc, const WCHAR *text, int n) {
    Size size = {0, 0};
    GetTextExtentPoint32W(dc, text, n, &size);
    return size.cx;
}

IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);


typedef struct {
    const char *name;
    const WCHAR *text;
    int width;
    UINT format;
} Case;

static const WCHAR HALF_A[] = L"Tf";
static const WCHAR HALF_B[] = L"XJ";
static const WCHAR HALF_C[] = L"YA";
static const WCHAR HALF_D[] = L"L-";
static const WCHAR HALF_E[] = L"LY.-";
static const WCHAR MARK_A[] = L"&Test";
static const WCHAR MARK_B[] = L"T&est";
static const WCHAR LINES[] = L"AVAT\r\nTo Yo";
static const WCHAR TABBED[] = L"T\te V\ta";
static const WCHAR LATIN[] = L"T\u00e4 V\u00f6 L\u00dd";
static const WCHAR GREEK[] = L"\u0393\u03b1 \u0391\u03a4";
static const WCHAR CYRILLIC[] = L"\u0413\u0434 \u0410\u0422";
static const WCHAR WORDY[] = L"To To To To AVAT AVAT";
static const WCHAR SPACES[] = L"A T. V, y";

static const Case CASES[] = {
    {"half_a", HALF_A, 0, 0x840u}, {"half_b", HALF_B, 0, 0x840u},   {"half_c", HALF_C, 0, 0x840u},   {"half_d", HALF_D, 0, 0x840u},
    {"half_e", HALF_E, 0, 0x840u}, {"mark_a", MARK_A, 0, 0x40u},    {"mark_b", MARK_B, 0, 0x40u},    {"lines", LINES, 0, 0x840u},
    {"tabbed", TABBED, 0, 0x840u}, {"latin", LATIN, 0, 0x840u},     {"greek", GREEK, 0, 0x840u},     {"cyrillic", CYRILLIC, 0, 0x840u},
    {"wrap", WORDY, 50, 0x850u},   {"wrapwide", WORDY, 90, 0x850u}, {"spaces", SPACES, 0, 0x840u},
};

static void scene(HDC dc, const char *face, int height, int weight, int italic, int extra) {
    static LogFont font;
    HGDIOBJ made, old;
    int c;
    widen(face, font.face);
    font.height = height;
    font.weight = weight;
    font.italic = (unsigned char)italic;
    font.charset = 1;
    made = CreateFontIndirectW(&font);
    old = SelectObject(dc, made);
    SetTextCharacterExtra(dc, extra);
    for (c = 0; c < (int)(sizeof CASES / sizeof CASES[0]); c++) {
        const Case *one = &CASES[c];
        RECT calc = {0, 0, 0, 0};
        int n = 0, tall;
        while (one->text[n] != 0) {
            n++;
        }
        calc.right = one->width;
        tall = DrawTextW(dc, one->text, n, &calc, one->format | 0x400u);
        put(face);
        field(" h=", height);
        field(" w=", weight);
        field(" i=", italic);
        field(" x=", extra);
        put(" ");
        put(one->name);
        {
            int at, plain = 1;
            for (at = 0; at < n; at++) {
                plain &= one->text[at] >= 0x20;
            }
            /* 制御文字のある並びの GetTextExtentPoint32W は問わない。 */
            field(" extent=", plain ? extent(dc, one->text, n) : 0);
        }
        field(" calc=", (int)calc.right);
        field("x", tall);
        put("\r\n");
    }
    SetTextCharacterExtra(dc, 0);
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    static const char *const FACES[] = {"Segoe UI", "Verdana"};
    HDC dc;
    int f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), 8, 8));
    for (f = 0; f < 2; f++) {
        scene(dc, FACES[f], -12, 400, 0, 0);
        scene(dc, FACES[f], -32, 400, 0, 0);
        scene(dc, FACES[f], -12, 400, 0, 2);
    }
    ExitProcess(42);
}
