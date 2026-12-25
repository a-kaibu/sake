/*
 * GDI+ の絵の色の並びの変換。14 個の並びの全ての組を、読む向き (GdipBitmapLockBits) と書く向き (GdipBitmapUnlockBits) で測る。
 *
 * 初めの画素はそのまま書き、多い画素は和で書く。
 */
#include "gdiplus.h"
typedef unsigned short WORD;
#include "gdipbmp.h"
#include "gdipsum.h"

/* `rows` 行の画素 (かけ算済みでも値の範囲を絞らない)。 */
static void scatter(DWORD bits, DWORD rows) {
    DWORD i, count = WIDE * bits / 16u * rows;
    for (i = 0; i < count; i++) {
        ((WORD *)pixels)[i] = (WORD)next_random();
    }
}

static PIXEL_BYTE target[WIDE * 8 * 2];

/* 並び `asked` の画素を、並び `format` の絵に書く。 */
static void write_as(DWORD format, DWORD asked) {
    GPOBJ image = NULL;
    BITMAPDATA data = {WIDE, 2, 0, 0, pixels, 0};
    DWORD status, i;
    for (i = 0; i < sizeof target; i++) {
        target[i] = (PIXEL_BYTE)i;
    }
    GdipCreateBitmapFromScan0(WIDE, 2, (int)(WIDE * bits_of(format) / 8u), format, target, &image);
    data.stride = (int)(WIDE * bits_of(asked) / 8u);
    data.format = asked;
    status = GdipBitmapLockBits(image, NULL, 6, asked, &data);
    say("write ");
    say_hex(format);
    say(" ");
    say_hex(asked);
    say("=");
    say_status(status);
    if (status == 0) {
        BITMAPDATA whole = {WIDE, 2, 0, 0, target, 0};
        whole.stride = (int)(WIDE * bits_of(format) / 8u);
        say(" ");
        say_status(GdipBitmapUnlockBits(image, &data));
        say(" ");
        say_hex(digest(&whole, bits_of(format)));
        say(" ");
        say_bytes(target, bits_of(format));
    }
    end_line();
    GdipDisposeImage(image);
}

static void every_pair(void) {
    DWORD i, j;
    for (i = 0; i < FORMATS; i++) {
        for (j = 0; j < FORMATS; j++) {
            scatter(bits_of(FORMAT[i]), 2);
            read_as("read", FORMAT[i], FORMAT[j], 2, 8);
            scatter(bits_of(FORMAT[j]), 2);
            write_as(FORMAT[i], FORMAT[j]);
        }
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipconv: start\r\n");
    token = gp_start();
    every_pair();
    GdiplusShutdown(token);
    say("gdipconv: end\r\n");
    gp_flush();
    ExitProcess(42);
}
