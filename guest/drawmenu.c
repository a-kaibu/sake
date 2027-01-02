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
IMPORT DWORD WINAPI GetSysColor(int index);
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


IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
typedef BOOL(WINAPI *SetColors)(int count, const int *indices, const DWORD *values);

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
    static const UINT STATES[] = {0, 1, 2, 4};
    static const UINT MORE[] = {0x100, 0x400, 0x101, 0x401, 0x201, 0x1001, 0x4001, 0x8001};
    static const int SIZES[][2] = {{13, 9}, {9, 13}, {16, 12}, {0, 0}, {-3, 4}};
    HDC screen, dc;
    HBRUSH ground;
    int i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, SIDE, SIDE));
    ground = CreateSolidBrush(0x00FF00FFu);
    {
        static const DWORD OWN[9] = {0x000000C0, 0x0000C000, 0x00C00000, 0x0000C0C0, 0x00C000C0, 0x00C0C000, 0x00404080, 0x00408040, 0x00804040};
        ((SetColors)GetProcAddress(LoadLibraryA("user32.dll"), "SetSysColors"))(9, INDICES, OWN);
    }
    for (i = 0; i < 9; i++) {
        colors[i] = GetSysColor(INDICES[i]);
        put_value("color", (DWORD)INDICES[i]);
        put_value(" is", colors[i]);
        put("\r\n");
    }
    for (i = 0; i < 4; i++) {
        for (j = 1; j <= 19; j++) {
            one(dc, ground, 2, STATES[i], 1, j, j);
        }
        for (j = 0; j < 5; j++) {
            one(dc, ground, 2, STATES[i], 1, SIZES[j][0], SIZES[j][1]);
        }
    }
    /* 縦横が違う大きさ: 短い辺を 9・12・13 にして、長い辺を一つずつ延ばす。 */
    for (i = 0; i < 4; i++) {
        static const int SHORT[] = {9, 12, 13};
        int k, longer;
        for (k = 0; k < 3; k++) {
            for (longer = SHORT[k] + 1; longer <= 19; longer++) {
                one(dc, ground, 2, STATES[i], 1, longer, SHORT[k]);
                one(dc, ground, 2, STATES[i], 1, SHORT[k], longer);
            }
        }
    }
    for (i = 0; i < 8; i++) {
        one(dc, ground, 2, MORE[i], 1, 13, 13);
    }
    ExitProcess(42);
}
