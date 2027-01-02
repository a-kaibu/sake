/*
 * Times New Roman の字を DrawTextA で描く (gdi32・user32)。Win16 の Castle of the Winds は持ち物の画面の欄の名前を
 * Times New Roman の高さ -12、太さ 400、品質 0 (既定) で描く。
 *
 * 寸法 (GetTextMetricsA と GetTextExtentPoint32A と GetCharABCWidthsA) と、白く塗った DIB に描いた画素を
 * 行ごとに色と続く数で書く (前の行と同じなら =)。
 */
#include "gdi.h"
#include "paint.h"
#include "out.h"

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT int WINAPI SetBkMode(HANDLE dc, int mode);
IMPORT int WINAPI DrawTextA(HDC dc, const char *text, int count, RECT *rect, UINT flags);

#define MARK 1234u
#define WIDTH 160
#define HEIGHT 112

static DWORD *bits;
static HDC memory;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

static void picture(void) {
    static DWORD last[WIDTH];
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        const DWORD *row = &bits[y * WIDTH];
        int equal = y != 0;
        for (x = 0; equal && x < WIDTH; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < WIDTH;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < WIDTH && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            if (color == 0xFFFFFFu) {
                put(".");
            } else if (color == 0xFF0000u) {
                put("#");
            } else if (color == 0xFFFF00u) {
                put("y");
            } else {
                put("?");
                put_hex(color);
            }
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}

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

IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec,
                                  DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int count, SIZE *size);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, UINT first, UINT last, ABC *widths);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);

static void draw(const char *name, const char *text, UINT flags, int right) {
    RECT rect;
    SIZE size = {0, 0};
    int got;
    int i;
    int length = 0;
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        bits[i] = 0xFFFFFFu;
    }
    rect.left = 2;
    rect.top = 1;
    rect.right = right;
    rect.bottom = HEIGHT;
    while (text[length] != 0) {
        length++;
    }
    GetTextExtentPoint32A(memory, text, length, &size);
    got = DrawTextA(memory, text, -1, &rect, flags);
    put("-- ");
    put(name);
    put_value(" got", (DWORD)got);
    put_value(" cx", (DWORD)size.cx);
    put_value(" cy", (DWORD)size.cy);
    put("\r\n");
    picture();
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
    BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    TEXTMETRICA metrics;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timesdraw: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    SelectObject(memory, CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0x12, "Times New Roman"));
    SetTextColor(memory, 0x000000FFu);
    SetBkMode(memory, 1);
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
    draw("armor", "Armor", 0x11u, 122);
    draw("upper_first", "ABCDEFGHIJKLM", 0x11u, 160);
    draw("upper_last", "NOPQRSTUVWXYZ", 0x11u, 160);
    draw("lower_first", "abcdefghijklm", 0x11u, 160);
    draw("lower_last", "nopqrstuvwxyz", 0x11u, 160);
    draw("digits", "0123456789 .,;:'\"!?", 0x11u, 160);
    draw("marks", "()-[]{}$%&&\"'", 0x11u, 160);
    draw("neck", "Neckwear", 0x11u, 60);
    draw("over", "Overgarment", 0x11u, 60);
    draw("bracers", "Bracers", 0x11u, 60);
    draw("gauntlets", "Gauntlets", 0x11u, 60);
    draw("boots", "Boots", 0x11u, 60);
    draw("ring", "Right Ring", 0x11u, 40);
    draw("shield", "Shield", 0x11u, 60);
    draw("weapon", "Weapon", 0x11u, 60);
    draw("pack", "Pack", 0x11u, 60);
    draw("purse", "Purse", 0x11u, 60);
    draw("helm", "Helmet", 0x11u, 60);
    draw("cloak", "Cloak", 0x11u, 60);
    draw("belt", "Belt", 0x11u, 60);
    ReleaseDC(NULL, screen);
    put("timesdraw: end\r\n");
    ExitProcess(42);
}
