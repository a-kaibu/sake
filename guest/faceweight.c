/*
 * CreateFontIndirectW の太さの境目を問うゲスト。家族の名前と斜体ごとに太さ 0 から 1000 を順に頼み、TEXTMETRICW の欄か幅が
 * 前の太さと変わる所だけ、選んだ書体の TEXTMETRICW の欄、名前、GetTextExtentPoint32W の幅、DrawTextW の DT_CALCRECT の幅を書く。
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
typedef struct {
    int height, ascent, descent, internal_leading, external_leading, average_width, max_width, weight, overhang, aspect_x, aspect_y;
    WCHAR first, last, fallback, brk;
    unsigned char italic, underlined, struck, pitch_family, charset;
} Metrics;

IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LogFont *font);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, Size *size);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, Metrics *metrics);
IMPORT int WINAPI GetTextFaceW(HDC dc, int count, WCHAR *name);
IMPORT int WINAPI DrawTextW(HDC dc, const WCHAR *text, int count, RECT *rect, UINT format);
IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

static const WCHAR SAMPLE[] = L"AVATAR To Test 123 fjord";

static void field(const char *name, int value) {
    put(name);
    number(value);
}

static void one(HDC dc, const char *face, int height, int weight, int italic) {
    static LogFont font;
    static Metrics metrics;
    static WCHAR name[64];
    static char narrow[64];
    HGDIOBJ made, old;
    Size size = {0, 0};
    RECT rect = {0, 0, 0, 0};
    int n, length = 0;
    for (n = 0; face[n] != 0; n++) {
        font.face[n] = (WCHAR)face[n];
    }
    font.face[n] = 0;
    font.height = height;
    font.weight = weight;
    font.italic = (unsigned char)italic;
    font.charset = 1;
    made = CreateFontIndirectW(&font);
    old = SelectObject(dc, made);
    put(face);
    field(" h=", height);
    field(" w=", weight);
    field(" i=", italic);
    GetTextMetricsW(dc, &metrics);
    GetTextFaceW(dc, 64, name);
    for (n = 0; name[n] != 0 && n < 63; n++) {
        narrow[n] = (char)name[n];
    }
    narrow[n] = 0;
    put(" [");
    put(narrow);
    put("]");
    field(" tm=", metrics.height);
    field(",", metrics.ascent);
    field(",", metrics.average_width);
    field(",", metrics.max_width);
    field(",", metrics.weight);
    field(",", metrics.italic);
    field(",", metrics.overhang);
    while (SAMPLE[length] != 0) {
        length++;
    }
    GetTextExtentPoint32W(dc, SAMPLE, length, &size);
    field(" extent=", size.cx);
    DrawTextW(dc, SAMPLE, length, &rect, 0x0C40u);
    field(" calc=", (int)rect.right);
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(made);
}

/* 選んだ書体の印。前の太さの印と違うときだけ書く。 */
static DWORD picked(HDC dc, const char *face, int weight, int italic) {
    static LogFont font;
    static Metrics metrics;
    HGDIOBJ made, old;
    Size size = {0, 0};
    int n;
    for (n = 0; face[n] != 0; n++) {
        font.face[n] = (WCHAR)face[n];
    }
    font.face[n] = 0;
    font.height = -16;
    font.weight = weight;
    font.italic = (unsigned char)italic;
    font.charset = 1;
    made = CreateFontIndirectW(&font);
    old = SelectObject(dc, made);
    GetTextMetricsW(dc, &metrics);
    GetTextExtentPoint32W(dc, SAMPLE, sizeof SAMPLE / sizeof SAMPLE[0] - 1, &size);
    SelectObject(dc, old);
    DeleteObject(made);
    return (DWORD)metrics.height * 31u + (DWORD)metrics.weight * 7u + (DWORD)size.cx * 3u + metrics.italic;
}

void entry(void) {
    static const char *const FACES[] = {"Segoe UI", "Verdana", "Segoe UI Light", "Segoe UI Semilight", "Segoe UI Semibold", "Segoe UI Black"};
    HDC dc;
    int f, w, italic;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), 8, 8));
    for (f = 0; f < 6; f++) {
        for (italic = 0; italic < 2; italic++) {
            DWORD last = 0;
            for (w = 0; w <= 1000; w++) {
                DWORD found = picked(dc, FACES[f], w, italic);
                if (found != last) {
                    last = found;
                    one(dc, FACES[f], -16, w, italic);
                }
            }
        }
    }
    ExitProcess(42);
}
