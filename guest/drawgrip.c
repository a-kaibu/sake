/*
 * DrawFrameControl の大きさを変えるつまみ (DFC_SCROLL の DFCS_SCROLLSIZEGRIP 8 と DFCS_SCROLLSIZEGRIPLEFT 0x10) の画素と戻り値と
 * 長方形。書き方は guest/drawedge.h と同じで、画像は 20x20、長方形の左上は (1, 1)。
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
    for (i = 0; i < 2; i++) {
        for (j = 0; j < 8; j++) {
            one(dc, ground, 3, i == 0 ? 8u : 0x10u, 1, SIZES[j][0], SIZES[j][1]);
        }
    }
    for (j = 0; j < 7; j++) {
        one(dc, ground, 3, 8, 1, NARROW[j][0], NARROW[j][1]);
    }
    for (j = 1; j <= 17; j++) {
        one(dc, ground, 3, 8, 1, j, j);
        one(dc, ground, 3, 0x10, 1, j, j);
    }
    ExitProcess(42);
}
