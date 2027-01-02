/*
 * 幅で折り返して字を描く DrawTextA (user32)。Win16 の Castle of the Winds は、知らせの文を旗 0x50 (DT_EXPANDTABS | DT_WORDBREAK) で、
 * 町の話を旗 0x810 (DT_NOPREFIX | DT_WORDBREAK) で描く。
 *
 * 画面の DC の既定の書体 (System) で、白く塗った DIB の上に赤い字を描き、答えと長方形と最後のエラーと、画素を行ごとに色と続く数で書く
 * (前の行と同じなら =)。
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

static void draw(const char *name, const char *text, int count, UINT flags, int left, int top, int right, int bottom, int mode) {
    RECT rect;
    int got;
    DWORD error;
    int i;
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        bits[i] = 0xFFFFFFu;
    }
    SetBkMode(memory, mode);
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    SetLastError(MARK);
    got = DrawTextA(memory, text, count, &rect, flags);
    error = GetLastError();
    put("-- ");
    put(name);
    put_value(" flags", flags);
    put_value(" got", (DWORD)got);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_value(" error", error);
    put("\r\n");
    picture();
}

void entry(void) {
    static const char SPELL[] = "You learn the spell of Heal Minor Wounds";
    static const char MIXED[] = "ab  cd\r\nef\tgh &ij && klmnopqrstuvwxyz";
    BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wrapdraw: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    SetTextColor(memory, 0x000000FFu);
    SetBkColor(memory, 0x0000FFFFu);
    draw("spell", SPELL, (int)length(SPELL), 0x50u, 2, 3, 122, 100, 1);
    draw("opaque", SPELL, -1, 0x50u, 2, 3, 122, 100, 2);
    draw("short", SPELL, -1, 0x50u, 5, 3, 85, 30, 1);
    draw("noclip", SPELL, -1, 0x150u, 5, 3, 85, 30, 1);
    draw("mixed", MIXED, -1, 0x50u, 3, 2, 63, 110, 1);
    draw("noprefix", MIXED, -1, 0x850u, 3, 2, 63, 110, 2);
    draw("narrow", SPELL, -1, 0x50u, 0, 0, 20, 112, 1);
    draw("empty", "", -1, 0x50u, 2, 3, 122, 100, 2);
    draw("none", SPELL, 0, 0x50u, 2, 3, 122, 100, 2);
    draw("edge", SPELL, -1, 0x50u, 5, 3, 85, 19, 1);
    draw("past", SPELL, -1, 0x50u, 5, 3, 85, 20, 1);
    draw("forty", SPELL, -1, 0x50u, 0, 0, 40, 112, 2);
    draw("measure20", SPELL, -1, 0x450u, 0, 0, 20, 112, 2);
    draw("measure40", SPELL, -1, 0x450u, 0, 0, 40, 112, 2);
    draw("breaks", "ab\r\n\r\ncd\r\n", -1, 0x50u, 2, 3, 122, 100, 2);
    draw("spaces", "  ab     cd   ", -1, 0x50u, 2, 3, 32, 100, 2);
    draw("bare", MIXED, -1, 0x10u, 3, 2, 63, 110, 1);
    draw("bare_noprefix", MIXED, -1, 0x810u, 3, 2, 63, 110, 2);
    draw("bare_noclip", MIXED, -1, 0x910u, 5, 3, 85, 30, 1);
    draw("bare_spell", SPELL, -1, 0x810u, 2, 3, 122, 100, 2);
    draw("bare_story", "Ruins.  Grimly,\r\n\r\nThe farm.\r\n", -1, 0x810u, 2, 3, 122, 100, 2);
    draw("bare_tabs", "ab\tcd\t\tef gh\t", -1, 0x810u, 2, 3, 122, 100, 2);
    draw("bare_narrow", "ab\tcd ef\tgh", -1, 0x810u, 2, 3, 24, 100, 1);
    draw("bare_head", "\tab cd", -1, 0x810u, 2, 3, 40, 100, 1);
    ReleaseDC(NULL, screen);
    put("wrapdraw: end\r\n");
    ExitProcess(42);
}
