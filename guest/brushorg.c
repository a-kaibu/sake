/*
 * ブラシの原点が、DC へ別のビットマップを選んだ後にどう残るか。GetBrushOrgEx の答えと、模様と網かけのブラシで塗った画素を読む。
 */
#include "answer.h"
#include "paint.h"
#include "lowhandle.h"

IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetBrushOrgEx(HDC dc, POINT *at);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);

#define SIDE 16
#define BLACK_PEN 7
#define ANSI_VAR_FONT 12

static BITMAPINFO256 info;
static HDC target;
static HBRUSH tile, hatch;

static HBITMAP section(int bits) {
    HBITMAP made;
    void *at;
    info.header.size = 40;
    info.header.width = SIDE;
    info.header.height = -SIDE;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    *(DWORD *)&info.colors[0] = 0;
    *(DWORD *)&info.colors[1] = 0xFFFFFF;
    LOW_HANDLE(made, CreateDIBSection(NULL, &info, 0, &at, NULL, 0));
    return made;
}

static void drawn(HBRUSH brush) {
    DWORD rows[SIDE];
    HGDIOBJ old = SelectObject(target, brush);
    int x, y;
    PatBlt(target, 0, 0, SIDE, SIDE, PATCOPY);
    SelectObject(target, old);
    for (y = 0; y < SIDE; y++) {
        rows[y] = 0;
        for (x = 0; x < SIDE; x++) {
            rows[y] = rows[y] << 1 | (GetPixel(target, x, y) == 0);
        }
    }
    words(" drawn", rows, SIDE);
}

static void origin(const char *name) {
    static POINT at;
    at.x = -7;
    at.y = -7;
    ANSWER(name, GetBrushOrgEx(target, &at));
    words(" at", &at, 2);
}

static void both(const char *name) {
    origin(name);
    drawn(tile);
    drawn(hatch);
}

void entry(void) {
    static const WORD corner[] = {0x7F00, 0xFF00, 0xFF00, 0xFF00, 0xFF00, 0xFF00, 0xFF00, 0xFF00};
    static const int depths[] = {1, 32, 8};
    WORD bytes[8];
    HBITMAP first, second;
    HGDIOBJ blank, taken;
    HDC busy;
    int i, saved;
    for (i = 0; i < 8; i++) {
        bytes[i] = (WORD)(corner[i] >> 8 | corner[i] << 8);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target = CreateCompatibleDC(NULL);
    tile = CreatePatternBrush(CreateBitmap(8, 8, 1, 1, bytes));
    hatch = CreateHatchBrush(4, 0);
    for (i = 0; i < 3; i++) {
        put_hex((DWORD)depths[i]);
        put("\r\n");
        first = section(depths[i]);
        second = section(depths[i]);
        blank = SelectObject(target, first);
        SetBrushOrgEx(target, 3, 5, NULL);
        both("set");
        SelectObject(target, first);
        both("same.again");
        SelectObject(target, second);
        both("other");
        SetBrushOrgEx(target, 2, 1, NULL);
        saved = SaveDC(target);
        SelectObject(target, first);
        both("saved.other");
        RestoreDC(target, saved);
        both("restored");
        SelectObject(target, blank);
        origin("blank");
        SelectObject(target, first);
        both("back");
        SelectObject(target, blank);
        SetBrushOrgEx(target, 6, 3, NULL);
        origin("set.on.blank");
        SelectObject(target, first);
        both("from.blank");
        SetBrushOrgEx(target, 4, 6, NULL);
        SelectObject(target, GetStockObject(BLACK_PEN));
        SelectObject(target, GetStockObject(ANSI_VAR_FONT));
        both("other.kinds");
        SelectObject(target, second);
        SetBrushOrgEx(target, 4, 6, NULL);
        both("equal.set");
        SelectObject(target, first);
        saved = SaveDC(target);
        both("lost.saved");
        RestoreDC(target, saved);
        both("lost.restored");
        saved = SaveDC(target);
        SetBrushOrgEx(target, 1, 2, NULL);
        both("lost.set");
        RestoreDC(target, saved);
        both("lost.back");
        SetBrushOrgEx(target, 5, 7, NULL);
        busy = CreateCompatibleDC(NULL);
        taken = SelectObject(busy, second);
        ANSWER("busy.select", SelectObject(target, second) != NULL);
        both("busy");
        SelectObject(busy, taken);
        DeleteDC(busy);
        SelectObject(target, blank);
    }
    first = CreateBitmap(SIDE, SIDE, 1, 1, NULL);
    second = CreateBitmap(SIDE, SIDE, 1, 1, NULL);
    SelectObject(target, first);
    SetBrushOrgEx(target, 3, 5, NULL);
    both("device");
    SelectObject(target, second);
    both("device.other");
    ExitProcess(42);
}
