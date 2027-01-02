/*
 * DrawFrameControl のメニューの印 (DFC_MENU の形 0・1・2・4) の画素と戻り値と長方形。書き方は
 * guest/drawedge.h と同じで、画像は 24x24、長方形の左上は (1, 1)。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI DrawFrameControl(HDC dc, RECT *rect, UINT type, UINT state);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT DWORD WINAPI GetTextColor(HDC dc);
IMPORT DWORD WINAPI GetBkColor(HDC dc);
IMPORT DWORD WINAPI SetTextColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HDC dc, DWORD color);

#define SIDE 24


/* 印は黒と白だけで描かれる (システムの色を 9 色とも替えても変わらない、2027-01-02 に CI の実機で確かめた)。 */
static char letter(DWORD color) {
    return color == 0x00FF00FFu ? '.' : color == 0 ? 'B' : color == 0x00FFFFFFu ? 'W' : '?';
}

/* DC の文字の色と背景の色を替えたときの画素の色。`T` は文字の色、`G` は背景の色。 */
static void colored(HDC dc, HBRUSH ground, UINT state) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {1, 1, 14, 14};
    char line[15 * 15 + 1];
    int x, y;
    FillRect(dc, &all, ground);
    SetTextColor(dc, 0x000000C0u);
    SetBkColor(dc, 0x0000C000u);
    DrawFrameControl(dc, &rect, 2, state);
    for (y = 0; y < 15; y++) {
        for (x = 0; x < 15; x++) {
            DWORD color = GetPixel(dc, x, y);
            line[y * 15 + x] = color == 0x000000C0u ? 'T' : color == 0x0000C000u ? 'G' : letter(color);
        }
    }
    line[15 * 15] = 0;
    put_value("colored s", state);
    put(" ");
    put(line);
    put_value(" text", GetTextColor(dc));
    put_value(" bk", GetBkColor(dc));
    put("\r\n");
    SetTextColor(dc, 0);
    SetBkColor(dc, 0x00FFFFFFu);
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

#define GRID 22

static void mark(HDC dc, HBRUSH ground, UINT state, int width, int height) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {1, 1, 1 + width, 1 + height};
    DWORD hash = 2166136261u;
    int x, y, count = 0, left = SIDE, top = SIDE;
    FillRect(dc, &all, ground);
    DrawFrameControl(dc, &rect, 2, state);
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            char seen = '.';
            if (x <= width + 2 && y <= height + 2) {
                seen = letter(GetPixel(dc, x, y));
            }
            hash = (hash ^ (DWORD)seen) * 16777619u;
            if (seen == 'B') {
                count++;
                left = x < left ? x : left;
                top = y < top ? y : top;
            }
        }
    }
    put_value(" x", (DWORD)left);
    put_value(" y", (DWORD)top);
    put_value(" n", (DWORD)count);
    put_value(" k", hash);
}

void entry(void) {
    static const UINT STATES[] = {0, 1, 2, 4};
    static const UINT MORE[] = {0x100, 0x200, 0x400, 0x1000, 0x2000, 0x4000, 0x8000};
    static const int SIZES[][2] = {{13, 9}, {9, 13}, {16, 12}, {0, 0}, {-3, 4}};
    HDC screen, dc;
    HBRUSH ground;
    int i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, SIDE, SIDE));
    ground = CreateSolidBrush(0x00FF00FFu);
    for (i = 0; i < 4; i++) {
        for (j = 1; j <= GRID; j++) {
            one(dc, ground, 2, STATES[i], 1, j, j);
        }
        for (j = 0; j < 5; j++) {
            one(dc, ground, 2, STATES[i], 1, SIZES[j][0], SIZES[j][1]);
        }
    }
    /* 縦横が違う大きさをすべて: 印の左上、黒い画素の数、画素の並びの要約を書く。 */
    for (j = 1; j <= GRID; j++) {
        int width;
        for (width = 1; width <= GRID; width++) {
            put_value("w", (DWORD)width);
            put_value(" h", (DWORD)j);
            for (i = 0; i < 4; i++) {
                mark(dc, ground, STATES[i], width, j);
            }
            put("\r\n");
        }
    }
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 7; j++) {
            one(dc, ground, 2, STATES[i] | MORE[j], 1, 13, 13);
        }
    }
    for (i = 0; i < 4; i++) {
        colored(dc, ground, STATES[i]);
    }
    ExitProcess(42);
}
