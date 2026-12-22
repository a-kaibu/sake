/*
 * ビデオメモリの一つの面の中の、拡大と縮小の転送。二つの矩形が重なるときと重ならないときで、写す画素が違うか。
 */
#include "ddpix.h"

static const struct form RGB32 = IS_RGB32;

/*
 * 64 × 64 の面の、`down` の向きの `at` からの `from` 画素を、`into` からの `to` 画素にする。`apart` は、直角の向きに矩形を離す画素の数。
 * 書く前の画素は、転送元と転送先のある列 (行) で、`down` の向きの番号。
 */
static void scale(void *surface, DWORD down, DWORD from, DWORD to, DWORD at, DWORD into, DWORD apart) {
    DWORD ends[8] = {0, 0, 2, 2, 0, 0, 2, 2};
    BYTE *pixels = open_pixels(surface);
    HRESULT hr;
    DWORD x;
    DWORD y;
    DWORD i;
    for (y = 0; y < 4; y++) {
        x = y < 2 ? y : apart + y - 2;
        for (i = 0; i < 64; i++) {
            store(down != 0 ? pixels + i * got[4] + x * 4 : pixels + x * got[4] + i * 4, 4, i);
        }
    }
    close_pixels(surface);
    ends[1 - down] = apart;
    ends[3 - down] = apart + 2;
    ends[down] = into;
    ends[2 + down] = into + to;
    ends[4 + down] = at;
    ends[6 + down] = at + from;
    hr = ((BLT)SLOT(surface, 5))(surface, ends, surface, ends + 4, BLT_WAIT, NULL);
    put(down != 0 ? "down" : "across");
    word("from", from);
    word("to", to);
    word("at", at);
    word("into", into);
    word("apart", apart);
    word("hr", (DWORD)hr);
    put(" ");
    pixels = open_pixels(surface);
    for (i = into; i < into + to; i++) {
        digits(load(down != 0 ? pixels + i * got[4] + apart * 4 : pixels + i * 4 + apart * got[4], 4) - at);
    }
    close_pixels(surface);
    put("\r\n");
}

/* 両方の向きの重なる拡大: 32×6 の面の 12×3 を 24×6 にする。書く前の画素は番号。 */
static void both(const struct form *form) {
    DWORD ends[8] = {4, 0, 28, 6, 8, 1, 20, 4};
    DWORD bytes = form->format[2] / 8;
    void *surface = made(form, PLAIN | VIDEO, 32, 6);
    BYTE *pixels = open_pixels(surface);
    HRESULT hr;
    DWORD x;
    DWORD y;
    for (y = 0; y < 6; y++) {
        for (x = 0; x < 32; x++) {
            store(pixels + y * got[4] + x * bytes, bytes, y * 32 + x);
        }
    }
    close_pixels(surface);
    hr = ((BLT)SLOT(surface, 5))(surface, ends, surface, ends + 4, BLT_WAIT, NULL);
    put(form->name);
    word("both", (DWORD)hr);
    pixels = open_pixels(surface);
    for (y = 0; y < 6; y++) {
        put(" ");
        for (x = 0; x < 32; x++) {
            digits(load(pixels + y * got[4] + x * bytes, bytes));
        }
    }
    close_pixels(surface);
    put("\r\n");
    release(surface);
}

void entry(void) {
    static const struct form RGB565 = IS_RGB565;
    static const DWORD SIZES[][2] = {{2, 5}, {3, 6}, {3, 7}, {4, 8}, {5, 9}, {5, 16}, {7, 16}, {8, 20}, {12, 24}, {12, 17}, {16, 31}, {24, 12}, {17, 12}, {16, 7}, {9, 5}, {6, 3}, {12, 12}};
    /* 転送元と転送先の始まりと、直角の向きの間。初めの四つは重なり、後の四つは重ならない。 */
    static const DWORD PLACES[][3] = {{8, 4, 0}, {4, 8, 0}, {8, 8, 0}, {8, 4, 1}, {8, 4, 2}, {8, 4, 20}, {0, 32, 0}, {32, 0, 0}};
    void *surface;
    DWORD down;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddwithin: start\r\n");
    open_all(EX);
    surface = made(&RGB32, PLAIN | VIDEO, 64, 64);
    for (down = 0; down < 2; down++) {
        for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
            for (k = 0; k < sizeof PLACES / sizeof PLACES[0]; k++) {
                scale(surface, down, SIZES[i][0], SIZES[i][1], PLACES[k][0], PLACES[k][1], PLACES[k][2]);
            }
        }
    }
    release(surface);
    both(&RGB565);
    both(&RGB32);
    end_all();
    put("ddwithin: exit\r\n");
    ExitProcess(42);
}
