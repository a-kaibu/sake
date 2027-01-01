/*
 * TabbedTextOutA (user32)。
 *
 * 32 ビットの面に SYSTEM_FONT で、タブ位置の数 (無し・1・2・負)、タブの原点、始めと終わりのタブ、TA_UPDATECP、文字の寄せ、
 * 背景の塗り方を変えて描き、答え、現在の位置、面の行ごとの色と続く画素の数を書く。
 */
#include "gdi.h"
#include "out.h"

IMPORT DWORD WINAPI TabbedTextOutA(HDC dc, int x, int y, LPCSTR text, int count, int tabs, const int *stops, int origin);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *point);

#define WIDE 176
#define HIGH 20

static BITMAPINFO256 info;
static DWORD *pixels;
static HDC memory;

static void draw_at(int start, const char *name, const char *text, int count, int tabs, const int *stops, int origin, UINT align, int mode) {
    POINT at;
    DWORD result, error;
    int x, y;
    for (x = 0; x < WIDE * HIGH; x++) {
        pixels[x] = 0x00408080u;
    }
    SetBkMode(memory, mode);
    SetTextAlign(memory, align);
    MoveToEx(memory, 9, 1, 0);
    SetLastError(1234);
    result = TabbedTextOutA(memory, start, 2, text, count, tabs, stops, origin);
    error = GetLastError();
    GetCurrentPositionEx(memory, &at);
    GdiFlush();
    put(name);
    put("\r\n");
    line("  result", result);
    line("  error", error);
    line("  x", (DWORD)at.x);
    line("  y", (DWORD)at.y);
    for (y = 0; y < HIGH; y++) {
        int start = 0;
        for (x = 1; x <= WIDE; x++) {
            if (x == WIDE || pixels[y * WIDE + x] != pixels[y * WIDE + start]) {
                put(" ");
                put_hex(pixels[y * WIDE + start] & 0xFF);
                put("*");
                put_hex((DWORD)(x - start));
                start = x;
            }
        }
        put("\r\n");
    }
}

static void draw(const char *name, const char *text, int count, int tabs, const int *stops, int origin, UINT align, int mode) {
    draw_at(40, name, text, count, tabs, stops, origin, align, mode);
}

static const int equal[2] = {16, 50};
static const int zero[2] = {0, 90};
static const int unordered[3] = {90, 50, 120};
static const int narrow[2] = {-30, -120};
static const int minus[1] = {-30};
static const int fit[2] = {-32, -120};
static const int short_of[2] = {-31, -120};
static const int twenty[1] = {20};
static const int two[2] = {50, 90};
static const int one[1] = {30};
static const int right[2] = {-60, -110};
static const int mixed[3] = {20, -80, 100};

void entry(void) {
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDE;
    info.header.height = -HIGH;
    info.header.planes = 1;
    info.header.bit_count = 32;
    memory = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&pixels, 0, 0);
    SelectObject(memory, bitmap);
    SetBkColor(memory, 0x00C0C0C0u);
    SetTextColor(memory, 0);
    draw("default", "a\tbc\t\td", 7, 0, 0, 0, 0, 2);
    draw("default.count", "a\tbc\t\td", 7, 1, 0, 0, 0, 2);
    draw("two", "HP\t10\tz\twwwwwwww\tv", 18, 2, two, 40, 0, 2);
    draw("one", "ab\tcdefg\th\ti", 12, 1, one, 40, 0, 2);
    draw("right", "a\t12\t345\tx", 10, 2, right, 40, 0, 2);
    draw("mixed", "a\tb\t12\tc\td", 10, 3, mixed, 40, 0, 2);
    draw("origin", "a\tbc\td", 6, 2, two, 17, 0, 2);
    draw("edges", "\tab\t\t", 5, 2, two, 40, 0, 2);
    draw("exact", "aaaaaaa\tb", 9, 2, two, 40, 0, 2);
    draw("transparent", "a\tbc\td", 6, 2, two, 40, 0, 1);
    draw("empty", "abc", 0, 2, two, 40, 0, 2);
    draw("update", "a\tbc\td", 6, 2, two, 9, 1, 2);
    draw("right.align", "a\tbc\td", 6, 2, two, 40, 2, 2);
    draw("center.align", "a\tbc\td", 6, 2, two, 40, 6, 2);
    draw("equal", "ab\tc", 4, 2, equal, 40, 0, 2);
    draw("equal.default", "aaaaaaaa\tb", 10, 0, 0, 40, 0, 2);
    draw("equal.right", "aa\t12", 5, 2, narrow, 40, 0, 2);
    draw("right.wide", "a\twwww\tb", 8, 2, narrow, 40, 0, 2);
    draw("zero", "a\tb\tc", 5, 2, zero, 40, 0, 2);
    draw("unordered", "a\tb\tc\td", 7, 3, unordered, 40, 0, 2);
    draw("one.negative", "a\t12\t3", 6, 1, minus, 40, 0, 2);
    draw("one.equal", "aaaaa\tb", 7, 1, twenty, 40, 0, 2);
    draw("origin.after", "a\tb\tc", 5, 1, twenty, 100, 0, 2);
    draw("origin.negative", "a\tb", 3, 0, 0, -10, 0, 2);
    draw_at(100, "update.far", "a\tb", 3, 2, two, 40, 1, 2);
    draw_at(100, "update.plain", "abc", 3, 0, 0, 0, 1, 2);
    draw_at(5, "update.left", "a\tb\t", 4, 2, two, 40, 3, 2);
    SelectObject(memory, GetStockObject(17));
    draw("gui", "a\tb\tc", 5, 0, 0, 40, 0, 2);
    draw("gui.two", "a\tb\tc", 5, 2, two, 40, 0, 2);
    SelectObject(memory, GetStockObject(13));
    draw("fit", "aa\t12", 5, 2, fit, 40, 0, 2);
    draw("short", "aa\t12", 5, 2, short_of, 40, 0, 2);
    draw("one.negative.wide", "a\twwwww\t1", 9, 1, minus, 40, 0, 2);
    draw("one.negative.fit", "aa\t12\t3", 7, 1, fit, 40, 0, 2);
    ExitProcess(42);
}
