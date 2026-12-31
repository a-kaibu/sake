/*
 * guest/treepaint.c と guest/treeimage.c が共に使う、メモリの DC の画素の書き出し。画素は行ごとに (字 数) の並びで、前の行と同じ行は
 * "=" だけを書く。字は名前の欄の内側 t、白 W、黒 K、窓の灰 B、影の灰 G、選びの青 H、塗っていない緑 . で、他の色は <rrggbb>。
 */
#ifndef SAKE_GUEST_TREEPIXELS_H
#define SAKE_GUEST_TREEPIXELS_H

#include "treeprobe.h"

#define WIDTH 140
#define HEIGHT 100

static DWORD *pixels;
static HDC memory;

static void colour(DWORD value) {
    static const DWORD known[7] = {0xFFFFFFu, 0x000000u, 0xF0F0F0u, 0xA0A0A0u, 0x0078D7u, 0x00FF00u, 0x01000000u};
    static const char *names[7] = {"W", "K", "B", "G", "H", ".", "t"};
    int at;
    for (at = 0; at < 7; at++) {
        if (value == known[at]) {
            put(names[at]);
            return;
        }
    }
    put("<");
    for (at = 20; at >= 0; at -= 4) {
        char digit[2];
        digit[0] = "0123456789abcdef"[(value >> at) & 15u];
        digit[1] = 0;
        put(digit);
    }
    put(">");
}

static void decimal(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(digits + at);
}

/*
 * 名前の欄の内側 (縁の 1 画素を除く) の印。字の画素は書かない (MessageBox の書体の Segoe UI は字の命令を実行できず、
 * 画素が実機と違う)。
 */
static BYTE lettered[WIDTH * HEIGHT];

static void mask(void) {
    int at;
    int x;
    int y;
    for (at = 0; at < WIDTH * HEIGHT; at++) {
        lettered[at] = 0;
    }
    for (at = 0; at < 16; at++) {
        union {
            HANDLE item;
            RECT rect;
        } into;
        if (items[at] == NULL) {
            continue;
        }
        into.item = items[at];
        if (!SendMessageA(tree, 0x1104u, TRUE, (LPARAM)&into.rect)) {
            continue;
        }
        for (y = into.rect.top + 1; y < into.rect.bottom - 1; y++) {
            for (x = into.rect.left + 1; x < into.rect.right - 1; x++) {
                if (x >= 0 && x < WIDTH && y >= 0 && y < HEIGHT) {
                    lettered[y * WIDTH + x] = 1;
                }
            }
        }
    }
}

static DWORD shade(int x, int y) {
    int at = y * WIDTH + x;
    return lettered[at] ? 0x01000000u : pixels[at] & 0xFFFFFFu;
}

static BOOL same_row(int a, int b) {
    int x;
    for (x = 0; x < WIDTH; x++) {
        if (shade(x, a) != shade(x, b)) {
            return FALSE;
        }
    }
    return TRUE;
}

static void dump(void) {
    int y;
    mask();
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        int x = 0;
        if (y != 0 && same_row(y, y - 1)) {
            put("=\r\n");
            continue;
        }
        while (x < WIDTH) {
            DWORD value = shade(x, y);
            int count = 1;
            while (x + count < WIDTH && shade(x + count, y) == value) {
                count++;
            }
            colour(value);
            decimal(count);
            x += count;
        }
        put("\r\n");
    }
}

static void clear(void) {
    HBRUSH back = CreateSolidBrush(0x0000FF00u);
    RECT all = {0, 0, WIDTH, HEIGHT};
    FillRect(memory, &all, back);
    DeleteObject(back);
}

#endif
