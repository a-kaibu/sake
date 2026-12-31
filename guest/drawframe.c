/*
 * DrawFrameControl の押しボタン (DFC_BUTTON + DFCS_BUTTONPUSH) とスクロールの矢印 (DFC_SCROLL) の画素と戻り値と長方形。
 * 書き方は guest/drawedge.h と同じで、画像は 20x20、長方形の左上は注の無い行では (1, 1)。
 */

#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI DrawFrameControl(HDC dc, RECT *rect, UINT type, UINT state);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HDC WINAPI GetDC(HWND hwnd);

#define SIDE 20

static const int INDICES[] = {5, 6, 8, 15, 16, 18, 20, 21, 22};
static const char LETTERS[] = "wftbshdlk";
static DWORD colors[9];

static char letter(DWORD color) {
    int i;
    for (i = 0; i < 9; i++) {
        if (colors[i] == color) {
            return LETTERS[i];
        }
    }
    return color == 0x00FF00FFu ? '.' : '?';
}

static void one(HDC dc, HBRUSH ground, UINT type, UINT state, int left, int width, int height) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {left, 1, left + width, 1 + height};
    char line[SIDE * SIDE + 1];
    BOOL got;
    DWORD error;
    int x, y;
    FillRect(dc, &all, ground);
    SetLastError(1234);
    got = DrawFrameControl(dc, &rect, type, state);
    error = GetLastError();
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            line[y * SIDE + x] = letter(GetPixel(dc, x, y));
        }
    }
    line[SIDE * SIDE] = 0;
    put_value("t", type);
    put_value(" s", state);
    put_value(" w", (DWORD)width);
    put_value(" h", (DWORD)height);
    put_value(" r", (DWORD)got);
    put_value(" e", error);
    put_rect("", &rect);
    put(" ");
    put(line);
    put("\r\n");
}

void entry(void) {
    static const UINT PUSH[] = {0x10, 0x210, 0x410, 0x610, 0x110, 0x310, 0x4010, 0x4210, 0x4110, 0x8010, 0x8210, 0x2010, 0x2210, 0x1010};
    static const UINT SCROLL[] = {0, 1, 2, 3, 0x200, 0x201, 0x100, 0x101, 0x4000, 0x4200, 0x8000, 0x2000, 0x1000, 8, 0x10};
    static const UINT MORE[] = {0x410, 0x610, 0x4410, 0x8410};
    static const UINT ARROWS[] = {0x300, 0x4100, 0x8100};
    static const int NARROW[][2] = {{4, 4}, {4, 6}, {6, 4}, {3, 8}, {8, 3}, {16, 16}, {17, 17}};
    static const int SIZES[][2] = {{14, 14}, {13, 9}, {8, 12}, {5, 5}, {3, 3}, {1, 1}, {0, 0}, {-3, 4}};
    HDC screen, dc;
    HBRUSH ground;
    int i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, SIDE, SIDE));
    ground = CreateSolidBrush(0x00FF00FFu);
    for (i = 0; i < 9; i++) {
        colors[i] = GetSysColor(INDICES[i]);
        put_value("color", (DWORD)INDICES[i]);
        put_value(" is", colors[i]);
        put("\r\n");
    }
    for (i = 0; i < 14; i++) {
        for (j = 0; j < 8; j++) {
            one(dc, ground, 4, PUSH[i], 1, SIZES[j][0], SIZES[j][1]);
        }
    }
    for (i = 0; i < 15; i++) {
        for (j = 0; j < 8; j++) {
            one(dc, ground, 3, SCROLL[i], 1, SIZES[j][0], SIZES[j][1]);
        }
    }
    for (i = 0; i < 4; i++) {
        one(dc, ground, 4, MORE[i], 1, 14, 14);
        one(dc, ground, 4, MORE[i], 2, 14, 14);
    }
    for (i = 0; i < 3; i++) {
        one(dc, ground, 3, ARROWS[i], 1, 14, 14);
    }
    for (j = 0; j < 7; j++) {
        one(dc, ground, 4, 0x10, 1, NARROW[j][0], NARROW[j][1]);
        one(dc, ground, 4, 0x410, 1, NARROW[j][0], NARROW[j][1]);
        one(dc, ground, 3, 0, 1, NARROW[j][0], NARROW[j][1]);
        one(dc, ground, 3, 0x200, 1, NARROW[j][0], NARROW[j][1]);
        one(dc, ground, 3, 8, 1, NARROW[j][0], NARROW[j][1]);
    }
    for (j = 1; j <= 17; j++) {
        one(dc, ground, 3, 8, 1, j, j);
        one(dc, ground, 3, 0x10, 1, j, j);
        for (i = 0; i < 4; i++) {
            one(dc, ground, 3, i, 1, j, j);
        }
    }
    ExitProcess(42);
}
