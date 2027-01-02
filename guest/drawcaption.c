/*
 * DrawFrameControl のキャプションのボタン (DFC_CAPTION の形 0 から 4) の画素と戻り値と長方形。書き方は
 * guest/drawedge.h と同じで、画像は 24x24、長方形の左上は (1, 1)。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

IMPORT DWORD WINAPI GetSysColor(int index);

IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI DrawFrameControl(HDC dc, RECT *rect, UINT type, UINT state);
IMPORT HDC WINAPI GetDC(HWND hwnd);

#define SIDE 24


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
    return color == 0x00FF00FFu ? '.' : color == 0 ? 'B' : color == 0x00FFFFFFu ? 'W' : '?';
}

static void one(HDC dc, HBRUSH ground, UINT state, int width, int height) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {1, 1, 1 + width, 1 + height};
    char line[SIDE * SIDE + 1];
    BOOL got;
    DWORD error;
    int x, y;
    FillRect(dc, &all, ground);
    SetLastError(1234);
    got = DrawFrameControl(dc, &rect, 1, state);
    error = GetLastError();
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            line[y * SIDE + x] = letter(GetPixel(dc, x, y));
        }
    }
    line[SIDE * SIDE] = 0;
    put_value("s", state);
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

/* 一画素ずつの色の並びの要約と、記号 (COLOR_BTNTEXT) の左上と画素の数。 */
static void mark(HDC dc, HBRUSH ground, UINT state, int width, int height) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {1, 1, 1 + width, 1 + height};
    DWORD hash = 2166136261u;
    DWORD text = GetSysColor(18);
    int x, y, count = 0, left = SIDE, top = SIDE;
    FillRect(dc, &all, ground);
    DrawFrameControl(dc, &rect, 1, state);
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            DWORD color = 0;
            if (x <= width + 2 && y <= height + 2) {
                color = GetPixel(dc, x, y);
                if (color == text) {
                    count++;
                    left = x < left ? x : left;
                    top = y < top ? y : top;
                }
            }
            hash = (hash ^ color) * 16777619u;
        }
    }
    put_value(" x", (DWORD)left);
    put_value(" y", (DWORD)top);
    put_value(" n", (DWORD)count);
    put_value(" k", hash);
}

void entry(void) {
    static const UINT FLAGS[] = {0x100, 0x200, 0x400, 0x1000, 0x2000, 0x4000, 0x8000, 0x300};
    HDC screen, dc;
    HBRUSH ground;
    int i, j, width;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, SIDE, SIDE));
    ground = CreateSolidBrush(0x00FF00FFu);
    for (i = 0; i < 9; i++) {
        colors[i] = GetSysColor(INDICES[i]);
    }
    for (i = 0; i < 5; i++) {
        for (j = 1; j <= GRID; j++) {
            one(dc, ground, (UINT)i, j, j);
        }
        for (j = 0; j < 8; j++) {
            one(dc, ground, (UINT)i | FLAGS[j], 16, 14);
        }
    }
    for (j = 1; j <= GRID; j++) {
        for (width = 1; width <= GRID; width++) {
            put_value("w", (DWORD)width);
            put_value(" h", (DWORD)j);
            for (i = 0; i < 5; i++) {
                mark(dc, ground, (UINT)i, width, j);
            }
            put("\r\n");
        }
    }
    ExitProcess(42);
}
