/*
 * GDI+ のパレットの絵へ書く色に最も近い番号を、5 ビットずつの全ての色で測るゲスト。初めのパレットと、並びの表せる番号より多い色や不透明でない色の
 * パレットへ書く。
 */
#include "gdiplus.h"
typedef unsigned short WORD;
#include "gdipbmp.h"
#include "gdipsum.h"

/* 5 ビットずつの全ての色を、パレットの並びの絵に書く。 */
static void every_color(void) {
    DWORD i, k;
    for (k = 0; k < 32768; k++) {
        ((WORD *)pixels)[k] = (WORD)k;
    }
    for (i = 0; i < 3; i++) {
        GPOBJ image = new_bitmap(WIDE, 128, FORMAT[i]);
        BITMAPDATA data = {WIDE, 128, WIDE * 2, 0x00021005, pixels, 0}, whole = {0, 0, 0, 0, NULL, 0};
        say("color ");
        say_hex(FORMAT[i]);
        say("=");
        say_status(GdipBitmapLockBits(image, NULL, 6, 0x00021005, &data));
        say_status(GdipBitmapUnlockBits(image, &data));
        GdipBitmapLockBits(image, NULL, 1, FORMAT[i], &whole);
        say(" ");
        say_hex(digest(&whole, bits_of(FORMAT[i])));
        GdipBitmapUnlockBits(image, &whole);
        end_line();
        GdipDisposeImage(image);
    }
}

/* 替えたパレットの絵へ、いろいろな色を書く。 */
static void own_palettes(void) {
    static DWORD palette[258];
    DWORD i, j, k;
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 6; j++) {
            GPOBJ image = new_bitmap(WIDE, 128, FORMAT[i]);
            BITMAPDATA data = {WIDE, 128, WIDE * 2, 0x00021005, pixels, 0}, whole = {0, 0, 0, 0, NULL, 0};
            palette[0] = 0;
            palette[1] = 1u << bits_of(FORMAT[i]);
            /* 並びの表せる番号より多い色 */
            if (j == 1) {
                palette[1] = 256;
            }
            for (k = 0; k < palette[1]; k++) {
                DWORD color = (next_random() << 16) | next_random();
                palette[2 + k] = j < 3 ? color | 0xff000000u : (j < 5 ? color : color & 0x00ffffffu);
            }
            if (j == 2) {
                palette[1] = palette[1] / 2 + 1;
            }
            for (k = 0; k < 32768; k++) {
                ((WORD *)pixels)[k] = (WORD)k;
            }
            say("own ");
            say_hex(FORMAT[i]);
            say("=");
            say_status(GdipSetImagePalette(image, palette));
            say_status(GdipBitmapLockBits(image, NULL, 6, 0x00021005, &data));
            say_status(GdipBitmapUnlockBits(image, &data));
            GdipBitmapLockBits(image, NULL, 1, FORMAT[i], &whole);
            say(" ");
            say_hex(digest(&whole, bits_of(FORMAT[i])));
            say(" ");
            say_bytes(whole.scan0, 256);
            GdipBitmapUnlockBits(image, &whole);
            end_line();
            GdipDisposeImage(image);
        }
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipnear: start\r\n");
    token = gp_start();
    every_color();
    own_palettes();
    GdiplusShutdown(token);
    say("gdipnear: end\r\n");
    gp_flush();
    ExitProcess(42);
}
