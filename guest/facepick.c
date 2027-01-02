/*
 * CreateFontIndirectW が太さと斜体から選ぶ書体を問うゲスト。家族の名前・高さ・太さ・斜体ごとに、選んだ書体のファイルの大きさ
 * (GetFontData)、TEXTMETRICW の欄、GetTextFaceW の名前、ASCII の並びの GetTextExtentPoint32W の幅、GetCharABCWidthsW の
 * ASCII の全ての字の印、DrawTextW の DT_CALCRECT の幅を書く。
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
typedef struct {
    int a;
    UINT b;
    int c;
} Abc;

IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LogFont *font);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, Size *size);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, Metrics *metrics);
IMPORT int WINAPI GetTextFaceW(HDC dc, int count, WCHAR *name);
IMPORT DWORD WINAPI GetFontData(HDC dc, DWORD table, DWORD offset, void *buffer, DWORD length);
IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, Abc *widths);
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
    static Abc widths[95];
    static char narrow[64];
    HGDIOBJ made, old;
    Size size = {0, 0};
    RECT rect = {0, 0, 0, 0};
    DWORD hash = 2166136261u;
    int n, i, length = 0;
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
    field("] data=", (int)GetFontData(dc, 0, 0, NULL, 0));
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
    if (GetCharABCWidthsW(dc, 0x20, 0x7E, widths)) {
        for (i = 0; i < 95; i++) {
            hash = (hash ^ (DWORD)widths[i].a) * 16777619u;
            hash = (hash ^ widths[i].b) * 16777619u;
            hash = (hash ^ (DWORD)widths[i].c) * 16777619u;
        }
        line(" abc", hash);
    } else {
        put(" abc=failed\r\n");
    }
    SelectObject(dc, old);
    DeleteObject(made);
}

/* 選んだ書体の印。前の太さの印と違うときだけ書く。 */
static DWORD picked(HDC dc, const char *face, int weight, int italic) {
    static LogFont font;
    static Metrics metrics;
    HGDIOBJ made, old;
    Size size = {0, 0};
    DWORD data;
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
    data = GetFontData(dc, 0, 0, NULL, 0);
    GetTextExtentPoint32W(dc, SAMPLE, sizeof SAMPLE / sizeof SAMPLE[0] - 1, &size);
    SelectObject(dc, old);
    DeleteObject(made);
    return data * 31u + (DWORD)metrics.weight * 7u + (DWORD)size.cx * 3u + metrics.italic;
}

void entry(void) {
    static const char *const FACES[] = {"Segoe UI", "Verdana", "Segoe UI Light", "Segoe UI Semilight", "Segoe UI Semibold", "Segoe UI Black", "Yu Gothic", "Meiryo"};
    HDC dc;
    int f, w, italic;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), 8, 8));
    for (f = 0; f < 8; f++) {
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
