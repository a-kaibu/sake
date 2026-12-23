/* ビデオメモリの一つの面の中の、同じ大きさと縮小の重なる転送。 */
#include "ddpix.h"

static const struct form PAL8 = IS_PAL8;
static const struct form RGB565 = IS_RGB565;
static const struct form RGB32 = IS_RGB32;

/* 32×6 の面の中の転送。画素は番号で、全部の行を書く。 */
static void overlapped(const struct form *form) {
    static const DWORD MOVES[][8] = {
        {9, 1, 25, 5, 8, 1, 24, 5},
        {10, 1, 26, 5, 8, 1, 24, 5},
        {11, 1, 27, 5, 8, 1, 24, 5},
        {13, 1, 29, 5, 8, 1, 24, 5},
        {7, 1, 23, 5, 8, 1, 24, 5},
        {5, 1, 21, 5, 8, 1, 24, 5},
        {8, 2, 24, 6, 8, 1, 24, 5},
        {8, 0, 24, 4, 8, 1, 24, 5},
        {9, 2, 25, 6, 8, 1, 24, 5},
        {8, 1, 20, 4, 4, 0, 28, 6},
    };
    DWORD bytes = form->format[2] / 8;
    void *surface = made(form, PLAIN | VIDEO, 32, 6);
    DWORD i;
    DWORD x;
    DWORD y;
    for (i = 0; i < sizeof MOVES / sizeof MOVES[0]; i++) {
        DWORD ends[8];
        HRESULT hr;
        BYTE *pixels = open_pixels(surface);
        for (x = 0; x < 8; x++) {
            ends[x] = MOVES[i][x];
        }
        for (y = 0; y < 6; y++) {
            for (x = 0; x < 32; x++) {
                store(pixels + y * got[4] + x * bytes, bytes, y * 32 + x);
            }
        }
        close_pixels(surface);
        hr = ((BLT)SLOT(surface, 5))(surface, ends, surface, ends + 4, 0x1000000, NULL);
        put(form->name);
        word("move", i);
        word("hr", (DWORD)hr);
        pixels = open_pixels(surface);
        for (y = 0; y < 6; y++) {
            put(" ");
            for (x = 0; x < 32; x++) {
                DWORD value = load(pixels + y * got[4] + x * bytes, bytes);
                digits(value);
            }
        }
        close_pixels(surface);
        put("\r\n");
    }
    release(surface);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddoverlap: start\r\n");
    open_all(EX);
    overlapped(&PAL8);
    overlapped(&RGB565);
    overlapped(&RGB32);
    end_all();
    put("ddoverlap: exit\r\n");
    ExitProcess(42);
}
