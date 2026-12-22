/*
 * GDI+ の絵の色の並びの変換を、色と不透明度の全ての組と、16 ビットの色の全ての値で測るゲスト。
 */
#include "gdiplus.h"
typedef unsigned short WORD;
#include "gdipbmp.h"
#include "gdipsum.h"

/* 色と不透明度の全ての組。 */
static void every_alpha(void) {
    DWORD x, y, i;
    for (y = 0; y < 256; y++) {
        for (x = 0; x < 256; x++) {
            PIXEL_BYTE *at = pixels + (y * 256 + x) * 4;
            at[0] = (PIXEL_BYTE)x;
            at[1] = (PIXEL_BYTE)(255 - x);
            at[2] = (PIXEL_BYTE)(x * 7);
            at[3] = (PIXEL_BYTE)y;
        }
    }
    read_as("alpha", ARGB, PARGB, 256, 0);
    read_as("alpha", PARGB, ARGB, 256, 0);
    for (i = 0; i < FORMATS; i++) {
        read_as("alpha", ARGB, FORMAT[i], 256, 4);
        read_as("alpha", PARGB, FORMAT[i], 256, 4);
    }
}

/* 16 ビットの色の全ての値。 */
static void every_word(void) {
    DWORD i;
    WORD *words = (WORD *)pixels;
    for (i = 0; i < 65536; i++) {
        words[i * 4] = (WORD)i;
        words[i * 4 + 1] = (WORD)(i * 3);
        words[i * 4 + 2] = (WORD)(65535 - i);
        words[i * 4 + 3] = (WORD)(i % 8200u);
    }
    read_as("word", 0x0034400d, ARGB, 256, 4);
    read_as("word", 0x001c400e, ARGB, 256, 4);
    read_as("word", 0x0034400d, 0x001c400e, 256, 4);
    read_as("word", 0x001c400e, 0x0034400d, 256, 4);
    read_as("word", 0x001c400e, PARGB, 256, 4);
    read_as("word", 0x0034400d, 0x0010300c, 256, 4);
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipdeep: start\r\n");
    token = gp_start();
    every_alpha();
    every_word();
    GdiplusShutdown(token);
    say("gdipdeep: end\r\n");
    gp_flush();
    ExitProcess(42);
}
