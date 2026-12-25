/*
 * 視覚スタイルの進み具合の棒の部品の絵の縦断シナリオ (uxtheme の OpenThemeData・DrawThemeBackground)。体験版 c02c の「インストール中」の
 * ページの棒 (msctls_progress32) は、「Progress」の部品 1 (枠と地)、5 (塗り)、8 (流れる光) を重ねた絵になる。
 *
 * 枠と塗りの画素は行ごとに色と続く数、前の行と同じなら = だけ。流れる光は、赤と緑の成分を画素ごとに 16 進 2 桁ずつ (青は赤と同じ) で、黒と
 * 白の地の全ての行を書き (差が不透明度になる)、棒の他の地では絵の要約だけを書く。
 * 体験版と同じ Common-Controls 6 の manifest (guest/themebar.rc) を持つ。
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

#define WIDE 487
#define TALL 19
#define LIGHT 127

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

/* 左上の `width` 画素の幅の行を、色と続く数で書く。 */
static void runs(int width) {
    int x;
    int y;
    for (y = 0; y < TALL; y++) {
        const DWORD *row = &bits[y * WIDE];
        int equal = y != 0;
        for (x = 0; equal && x < WIDE; x++) {
            equal = row[x] == row[x - WIDE];
        }
        if (equal) {
            put("=");
            continue;
        }
        put(y == 0 ? " " : "\r\n ");
        for (x = 0; x < width;) {
            DWORD color = row[x];
            int run = 0;
            while (x < width && row[x] == color) {
                x++;
                run++;
            }
            put_hex(color);
            put("*");
            put_count(run);
            put(" ");
        }
    }
    put("\r\n");
}

/* 流れる光の行: 赤と緑を 16 進 2 桁ずつ。青が赤と違う画素と、右の外の画素が地のままでないことを数える。 */
static void light(DWORD ground) {
    static const char DIGITS[] = "0123456789abcdef";
    static char line[LIGHT * 4 + 1];
    int odd = 0;
    int x;
    int y;
    for (y = 0; y < TALL; y++) {
        const DWORD *row = &bits[y * WIDE];
        for (x = 0; x < LIGHT; x++) {
            DWORD color = row[x];
            odd += (color >> 16 & 0xFFu) != (color & 0xFFu);
            line[x * 4] = DIGITS[color >> 20 & 15];
            line[x * 4 + 1] = DIGITS[color >> 16 & 15];
            line[x * 4 + 2] = DIGITS[color >> 12 & 15];
            line[x * 4 + 3] = DIGITS[color >> 8 & 15];
        }
        for (; x < WIDE; x++) {
            odd += row[x] != ground;
        }
        line[LIGHT * 4] = 0;
        put(" ");
        put(line);
        put("\r\n");
    }
    put_value(" odd", (DWORD)odd);
    put("\r\n");
}

/* 全ての画素の FNV-1a の要約。 */
static void digest(void) {
    DWORD hash = 0x811C9DC5u;
    int i;
    for (i = 0; i < WIDE * TALL; i++) {
        hash = (hash ^ (bits[i] & 0xFFFFFFu)) * 0x01000193u;
    }
    put_value(" digest", hash);
    put("\r\n");
}

static void draw(HANDLE theme, int part, DWORD ground, const RECT *rect, const RECT *clip) {
    LONG result;
    DWORD error;
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        bits[i] = ground;
    }
    SetLastError(MARK);
    result = DrawThemeBackground(theme, memory, part, 1, rect, clip);
    error = GetLastError();
    GdiFlush();
    put_value("draw part", (DWORD)part);
    put_rect(" rect", rect);
    put_value(" ground", ground);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
}

void entry(void) {
    static const unsigned short PROGRESS[] = {'P', 'r', 'o', 'g', 'r', 'e', 's', 's', 0};
    static const DWORD GROUNDS[] = {0xBCBCBCu, 0xE6E6E6u, 0x0F7B0Fu};
    static const int WIDTHS[] = {61, 100, 122, 274, 486, 487};
    static const RECT HALF = {0, 0, 90, TALL};
    BITMAPINFO1 info = {40, WIDE, -TALL, 1, 32, {0}};
    RECT rect = {0, 0, WIDE, TALL};
    HWND hwnd;
    HANDLE theme;
    DWORD error;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("themebar: start\r\n");
    hwnd = CreateWindowExA(0, "STATIC", "", 0, 0, 0, 0, 0, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetLastError(MARK);
    theme = OpenThemeData(hwnd, PROGRESS);
    error = GetLastError();
    put_value("open", theme != NULL);
    put_value(" error", error);
    put("\r\n");
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    draw(theme, 1, 0x123456u, &rect, NULL);
    runs(WIDE);
    for (i = 1; i <= 60; i++) {
        rect.right = i;
        draw(theme, 5, 0x123456u, &rect, NULL);
        runs(62);
    }
    for (i = 0; i < 6; i++) {
        rect.right = WIDTHS[i];
        draw(theme, 5, 0xE6E6E6u, &rect, NULL);
        runs(WIDE);
    }
    rect.right = LIGHT;
    draw(theme, 8, 0, &rect, NULL);
    light(0);
    draw(theme, 8, 0xFFFFFFu, &rect, NULL);
    light(0xFFFFFFu);
    for (i = 0; i < 3; i++) {
        draw(theme, 8, GROUNDS[i], &rect, NULL);
        digest();
    }
    /* 左にはみ出して右で切られる光。 */
    rect.left = -30;
    rect.right = LIGHT - 30;
    draw(theme, 8, 0x0F7B0Fu, &rect, NULL);
    digest();
    draw(theme, 8, 0x0F7B0Fu, &rect, &HALF);
    digest();
    SetLastError(MARK);
    i = (int)CloseThemeData(theme);
    error = GetLastError();
    put_value("close", (DWORD)i);
    put_value(" error", error);
    put("\r\n");
    put("themebar: end\r\n");
    ExitProcess(42);
}
