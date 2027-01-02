/*
 * Times New Roman の字の寸法 (gdi32・user32)。Win16 の Castle of the Winds は持ち物の画面の欄の名前を
 * Times New Roman の高さ -12、太さ 400、品質 0 (既定) で描く。
 *
 * GetTextMetricsA と GetCharABCWidthsA と、欄の名前の GetTextExtentPoint32A と DrawTextA (DT_CALCRECT) の大きさを書く。
 * 字の組の詰めは DrawTextA だけが使う ("Weapon" の W と e)。
 */
#include "gdi.h"
#include "paint.h"
#include "out.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

typedef struct {
    int abcA;
    UINT abcB;
    int abcC;
} ABC;

typedef struct {
    LONG tmHeight, tmAscent, tmDescent, tmInternalLeading, tmExternalLeading, tmAveCharWidth, tmMaxCharWidth, tmWeight;
    LONG tmOverhang, tmDigitizedAspectX, tmDigitizedAspectY;
    unsigned char tmFirstChar, tmLastChar, tmDefaultChar, tmBreakChar, tmItalic, tmUnderlined, tmStruckOut, tmPitchAndFamily, tmCharSet;
} TEXTMETRICA;

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    WORD planes;
    WORD bit_count;
    DWORD compression;
    DWORD size_image;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT HGDIOBJ WINAPI CreateDIBSection(HDC dc, const void *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT int WINAPI DrawTextA(HDC dc, const char *text, int count, RECT *rect, UINT flags);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec,
                                  DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int count, SIZE *size);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, UINT first, UINT last, ABC *widths);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static HDC memory;

static void measure(const char *text) {
    RECT rect = {0, 0, 160, 100};
    SIZE size = {0, 0};
    int length = 0;
    int got;
    while (text[length] != 0) {
        length++;
    }
    GetTextExtentPoint32A(memory, text, length, &size);
    got = DrawTextA(memory, text, -1, &rect, 0x400u);
    put(text);
    put_value(" cx", (DWORD)size.cx);
    put_value(" cy", (DWORD)size.cy);
    put_value(" got", (DWORD)got);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put("\r\n");
}

static void widths(int first, int last) {
    ABC abc[95];
    int code;
    GetCharABCWidthsA(memory, (UINT)first, (UINT)last, abc);
    for (code = first; code <= last; code++) {
        put_value("abc", (DWORD)code);
        put_value(" a", (DWORD)abc[code - first].abcA);
        put_value(" b", abc[code - first].abcB);
        put_value(" c", (DWORD)abc[code - first].abcC);
        put("\r\n");
    }
}

void entry(void) {
    BITMAPINFO1 info = {40, 64, -32, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    DWORD *bits;
    TEXTMETRICA metrics;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timesmetrics: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    /* ClearType は 32 ビットの面を選んだ DC でだけ測られる (1 ビットの面では白黒の幅になる)。 */
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    SelectObject(memory, CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0x12, "Times New Roman"));
    GetTextMetricsA(memory, &metrics);
    put_value("height", (DWORD)metrics.tmHeight);
    put_value(" ascent", (DWORD)metrics.tmAscent);
    put_value(" descent", (DWORD)metrics.tmDescent);
    put_value(" internal", (DWORD)metrics.tmInternalLeading);
    put_value(" external", (DWORD)metrics.tmExternalLeading);
    put_value(" average", (DWORD)metrics.tmAveCharWidth);
    put_value(" max", (DWORD)metrics.tmMaxCharWidth);
    put_value(" overhang", (DWORD)metrics.tmOverhang);
    put_value(" pitch", metrics.tmPitchAndFamily);
    put("\r\n");
    /* ClearType の命令の実行で 'N' と '|' の左右の端は Windows と合わないので、その二字を除いて尋ねる。 */
    widths(32, 'N' - 1);
    widths('N' + 1, '|' - 1);
    widths('|' + 1, 126);
    measure("Armor");
    measure("Neckwear");
    measure("Overgarment");
    measure("Bracers");
    measure("Gauntlets");
    measure("Boots");
    measure("Right Ring");
    measure("Shield");
    measure("Weapon");
    measure("Pack");
    measure("Purse");
    measure("Helmet");
    measure("Cloak");
    measure("Belt");
    ReleaseDC(NULL, screen);
    put("timesmetrics: end\r\n");
    ExitProcess(42);
}
