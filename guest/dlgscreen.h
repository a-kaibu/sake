/*
 * 画面のダイアログを問うゲスト (guest/dxmenu.h・dlgstart.c) が使う、位置・WINDOWPOS・画素の書き方。
 */
#ifndef DLGSCREEN_H
#define DLGSCREEN_H

#include "gdi.h"
#include "input.h"
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);


static void screen_rect(const char *name, HWND hwnd) {
    RECT r;
    GetWindowRect(hwnd, &r);
    put(name);
    put("=");
    put_hex((DWORD)r.left);
    put(",");
    put_hex((DWORD)r.top);
    put(",");
    put_hex((DWORD)(r.right - r.left));
    put(",");
    put_hex((DWORD)(r.bottom - r.top));
    put("\r\n");
}

/* WINDOWPOS の位置・大きさ・旗と、後ろの窓があるか。 */
static void position(const WINDOWPOS *pos) {
    put(" pos=");
    put_hex((DWORD)pos->x);
    put(",");
    put_hex((DWORD)pos->y);
    put(",");
    put_hex((DWORD)pos->cx);
    put(",");
    put_hex((DWORD)pos->cy);
    put(" flags=");
    put_hex(pos->flags);
    put(" after=");
    put_hex((DWORD)(pos->insert_after != NULL));
}

/* 二つの行 `a` と `b` の、上の 8 ビットを除いた画素が同じか。 */
static int same_row(const DWORD *a, const DWORD *b, DWORD wide) {
    DWORD differs = 0, left = wide;
    const DWORD *from = a, *to = b;
    unsigned char equal;
    __asm__("repe cmpsl\n\tsete %0" : "=q"(equal), "+S"(from), "+D"(to), "+c"(left) : : "cc", "memory");
    if (equal) {
        return 1;
    }
    for (; wide >= 8; wide -= 8, a += 8, b += 8) {
        differs = (a[0] ^ b[0]) | (a[1] ^ b[1]) | (a[2] ^ b[2]) | (a[3] ^ b[3]) | (a[4] ^ b[4]) | (a[5] ^ b[5]) | (a[6] ^ b[6]) | (a[7] ^ b[7]);
        if ((differs & 0xFFFFFFu) != 0) {
            return 0;
        }
    }
    for (; wide != 0; wide--) {
        differs |= *a++ ^ *b++;
    }
    return (differs & 0xFFFFFFu) == 0;
}

/* ダイアログ `dialog` のクライアントの画素。行ごとに「色*数」を並べ、前の行と同じ行は数だけにする。 */
static void pixels(HWND dialog, const char *name) {
    BITMAPINFO256 info;
    RECT client;
    DWORD *bits = NULL;
    HDC screen = GetDC(dialog);
    HDC memory = CreateCompatibleDC(screen);
    HBITMAP bitmap;
    HGDIOBJ was;
    DWORD x, y, wide, high, same = 0;
    unsigned char *raw = (unsigned char *)&info;
    GetClientRect(dialog, &client);
    wide = (DWORD)client.right;
    high = (DWORD)client.bottom;
    for (x = 0; x < sizeof info; x++) {
        raw[x] = 0;
    }
    *(DWORD *)&raw[0] = 40;
    *(LONG *)&raw[4] = (LONG)wide;
    *(LONG *)&raw[8] = -(LONG)high;
    *(DWORD *)&raw[12] = 1u | 32u << 16;
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&bits, NULL, 0);
    was = SelectObject(memory, bitmap);
    BitBlt(memory, 0, 0, (int)wide, (int)high, screen, 0, 0, 0x00CC0020u);
    GdiFlush();
    put("pixels ");
    put(name);
    put(" ");
    put_hex(wide);
    put(",");
    put_hex(high);
    put("\r\n");
    for (y = 0; y < high; y++) {
        const DWORD *row = bits + y * wide;
        if (y != 0 && same_row(row - wide, row, wide)) {
            same++;
            continue;
        }
        if (same != 0) {
            line(" same", same);
            same = 0;
        }
        x = 0;
        while (x < wide) {
            DWORD color = row[x] & 0xFFFFFFu;
            DWORD run, from = x;
            char text[32];
            int n = 0, k;
            while (x + 4 <= wide && (((row[x] ^ color) | (row[x + 1] ^ color) | (row[x + 2] ^ color) | (row[x + 3] ^ color)) & 0xFFFFFFu) == 0) {
                x += 4;
            }
            while (x < wide && (row[x] & 0xFFFFFFu) == color) {
                x++;
            }
            run = x - from;
            text[n++] = ' ';
            for (k = 20; k >= 0; k -= 4) {
                DWORD nibble = color >> k & 15u;
                text[n++] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
            }
            text[n++] = '*';
            if (run >= 100) {
                text[n++] = (char)('0' + run / 100);
            }
            if (run >= 10) {
                text[n++] = (char)('0' + run / 10 % 10);
            }
            text[n++] = (char)('0' + run % 10);
            text[n] = 0;
            put(text);
        }
        put("\r\n");
    }
    line(" same", same);
    SelectObject(memory, was);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(dialog, screen);
}

#endif
