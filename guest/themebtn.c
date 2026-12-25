/*
 * 視覚スタイルのボタンの部品の絵の縦断シナリオ (uxtheme の OpenThemeData・DrawThemeBackground・CloseThemeData)。体験版 c02c の
 * TNewCheckListBox は、一覧の行の前へ「Button」の部品 2 (ラジオ) と 3 (チェック) を 13x13 の長方形に、同じ長方形の切り取りで描く。
 *
 * 白と黒と灰の地に描いた画素を書く (地の色で混ざり方が分かる)。画素は行ごとに色と続く数、前の行と同じなら = だけ。
 * 体験版と同じ Common-Controls 6 の manifest (guest/themebtn.rc) を持つ。
 */
#include "winlog.h"

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD rest[7];
} BITMAPINFO1;

IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT HANDLE WINAPI OpenThemeData(HWND hwnd, const unsigned short *classes);
IMPORT LONG WINAPI CloseThemeData(HANDLE theme);
IMPORT LONG WINAPI DrawThemeBackground(HANDLE theme, HANDLE dc, int part, int state, const RECT *rect, const RECT *clip);

#define SIDE 17

static DWORD *bits;
static HANDLE memory;

static void put_count(int value) {
    if (value >= 10) {
        put_count(value / 10);
    }
    {
        char digit[2] = {(char)('0' + value % 10), 0};
        put(digit);
    }
}

static void rows(void) {
    static DWORD last[SIDE];
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < SIDE; y++) {
        const DWORD *row = &bits[y * SIDE];
        int equal = y != 0;
        for (x = 0; equal && x < SIDE; x++) {
            equal = row[x] == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < SIDE;) {
            DWORD color = row[x];
            int run = 0;
            while (x < SIDE && row[x] == color) {
                last[x] = color;
                x++;
                run++;
            }
            put_hex(color);
            put("*");
            put_count(run);
            put(" ");
        }
        put("\r\n");
    }
}

static void draw(HANDLE theme, int part, int kind, DWORD ground, const RECT *rect, const RECT *clip) {
    LONG result;
    DWORD error;
    int i;
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        bits[i] = ground;
    }
    SetLastError(MARK);
    result = DrawThemeBackground(theme, memory, part, kind, rect, clip);
    error = GetLastError();
    put_value("draw part", (DWORD)part);
    put_value(" state", (DWORD)kind);
    put_value(" ground", ground);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
    rows();
}

void entry(void) {
    static const unsigned short BUTTON[] = {'B', 'u', 't', 't', 'o', 'n', 0};
    static const unsigned short UNKNOWN[] = {'S', 'a', 'k', 'e', 'N', 'o', 'n', 'e', 0};
    static const DWORD GROUNDS[] = {0xFFFFFFu, 0, 0xF0F0F0u};
    static const RECT RECT13 = {2, 2, 15, 15};
    static const RECT HALF = {2, 2, 9, 15};
    BITMAPINFO1 info = {40, SIDE, -SIDE, 1, 32, {0}};
    HWND hwnd;
    HANDLE theme;
    HANDLE again;
    HANDLE none;
    DWORD error;
    int i;
    int ground;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("themebtn: start\r\n");
    hwnd = CreateWindowExA(0, "STATIC", "", 0, 0, 0, 0, 0, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetLastError(MARK);
    theme = OpenThemeData(hwnd, BUTTON);
    error = GetLastError();
    put_value("open", theme != NULL);
    put_value(" error", error);
    put("\r\n");
    SetLastError(MARK);
    again = OpenThemeData(hwnd, BUTTON);
    error = GetLastError();
    put_value("again", again != NULL);
    put_value(" same", again == theme);
    put_value(" error", error);
    put("\r\n");
    SetLastError(MARK);
    none = OpenThemeData(hwnd, UNKNOWN);
    error = GetLastError();
    put_value("unknown", none != NULL);
    put_value(" error", error);
    put("\r\n");
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    for (ground = 0; ground < 3; ground++) {
        for (i = 1; i <= 8; i++) {
            draw(theme, 2, i, GROUNDS[ground], &RECT13, &RECT13);
        }
        for (i = 1; i <= 12; i++) {
            draw(theme, 3, i, GROUNDS[ground], &RECT13, &RECT13);
        }
    }
    draw(theme, 3, 5, 0xFFFFFFu, &RECT13, NULL);
    draw(theme, 3, 5, 0xFFFFFFu, &RECT13, &HALF);
    SetLastError(MARK);
    i = (int)CloseThemeData(again);
    error = GetLastError();
    put_value("close", (DWORD)i);
    put_value(" error", error);
    put("\r\n");
    SetLastError(MARK);
    i = (int)CloseThemeData(theme);
    error = GetLastError();
    put_value("close.last", (DWORD)i);
    put_value(" error", error);
    put("\r\n");
    put("themebtn: end\r\n");
    ExitProcess(42);
}
