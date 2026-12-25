/*
 * GDI+ の絵の画素を、呼び元の置き場所 (ImageLockModeUserInputBuf) との間で写す GdipBitmapLockBits と GdipBitmapUnlockBits を測り、
 * 書き換えた記述の返却も通すゲスト。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdiplend.h"

/* 呼び元の置き場所 (ImageLockModeUserInputBuf)。 */
static void buffers(void) {
    static const int STRIDES[9] = {64, 20, 19, 21, 0, -64, -20, 4, 1};
    static const DWORD FROM[5] = {9, 7, 2, 1, 0};
    DWORD i, j, k, m;
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 9; j++) {
            for (k = 5; k < 8; k++) {
                for (m = 0; m < 4; m++) {
                    int rect[4] = {2, 1, 5, 2};
                    GPOBJ image;
                    BITMAPDATA data = {5, 2, 0, 0, mine + 128, 95};
                    DWORD status;
                    DWORD format = m == 0 ? ARGB : FORMAT[m == 1 ? FROM[i] : 3 - m];
                    if (m > 1 && FORMAT[FROM[i]] == format) {
                        continue;
                    }
                    image = lend(FORMAT[FROM[i]]);
                    rect[0] += (int)(j & 1u);
                    data.stride = STRIDES[j];
                    data.format = format;
                    fill(mine, sizeof mine);
                    status = GdipBitmapLockBits(image, rect, k, format, &data);
                    say("buffer ");
                    say_hex(FORMAT[FROM[i]]);
                    say(" ");
                    say_hex((DWORD)STRIDES[j]);
                    say(" ");
                    say_hex(k);
                    say(" ");
                    say_hex(format);
                    say("=");
                    say_status(status);
                    say_data(&data);
                    say(" ");
                    say_bytes(mine + 56, 144);
                    say(" ");
                    say_status(GdipBitmapUnlockBits(image, &data));
                    say(" ");
                    say_bytes(given + STRIDE, 48);
                    say(" ");
                    say_bytes(given + 2 * STRIDE, 48);
                    end_line();
                    GdipDisposeImage(image);
                }
            }
        }
    }
}

/* 返すときに渡す記述を書き換える。 */
static void altered(void) {
    DWORD i;
    for (i = 0; i < 9; i++) {
        static const int RECT[4] = {1, 1, 4, 2};
        GPOBJ image = new_bitmap(8, 4, ARGB);
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0}, kept, whole = {0, 0, 0, 0, NULL, 0};
        PIXEL_BYTE *at;
        DWORD y;
        GdipBitmapLockBits(image, RECT, 3, FORMAT[7], &data);
        kept = data;
        for (y = 0; y < 24; y++) {
            data.scan0[y] = (PIXEL_BYTE)(16 + y);
        }
        at = data.scan0;
        fill(mine, sizeof mine);
        if (i == 1) data.width = 2;
        if (i == 2) data.height = 1;
        if (i == 3) data.stride = 4;
        if (i == 4) { data.format = ARGB; data.width = 3; }
        if (i == 5) data.reserved = data.reserved & 0xffff0000u;
        if (i == 6) data.reserved = 0;
        if (i == 7) { data.width = 5; data.stride = 8; }
        if (i == 8) { data.width = 0; data.height = 0; data.stride = 0; data.format = 0; data.scan0 = NULL; data.reserved = 0; }
        say("altered ");
        say_hex(i);
        refused("", GdipBitmapUnlockBits(image, &data));
        say(at == data.scan0 ? "same" : "changed");
        say_words((const DWORD *)&data, 4);
        end_line();
        GdipBitmapUnlockBits(image, &kept);
        GdipBitmapLockBits(image, NULL, 1, ARGB, &whole);
        for (y = 0; y < 4; y++) {
            say(" ");
            say_bytes(whole.scan0 + y * 32, 32);
        }
        end_line();
        GdipBitmapUnlockBits(image, &whole);
        GdipDisposeImage(image);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbuf: start\r\n");
    token = gp_start();
    buffers();
    altered();
    GdiplusShutdown(token);
    say("gdipbuf: end\r\n");
    gp_flush();
    ExitProcess(42);
}
