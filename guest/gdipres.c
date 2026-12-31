/* 画像の解像度の取得と指定 (GdipGet...Resolution、GdipBitmapSetResolution) を測るゲスト。正解は Windows の出力 (guest/gdipres.golden)。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdipres.h"
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, REAL *value);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, REAL *value);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, REAL x, REAL y);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *clone);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);
static void read(GPOBJ image) {
    DWORD h = 0x11111111, v = 0x22222222, f = 0, s;
    s = GdipGetImageHorizontalResolution(image, (REAL *)&h);
    say(" h="); say_dec(s); say(":"); say_hex(h);
    s = GdipGetImageVerticalResolution(image, (REAL *)&v);
    say(" v="); say_dec(s); say(":"); say_hex(v);
    GdipGetImageFlags(image, &f);
    say(" flags="); say_hex(f);
}
void entry(void) {
    DWORD token, k, s, h;
    GPOBJ image = NULL, clone = NULL;
    static const DWORD sets[][2] = {{0x42900000, 0x42900000}, {0x42c00000, 0x42c00000}, {0x43960000, 0x42c80000}, {0, 0x42c00000}, {0x42c00000, 0}, {0xbf800000, 0x42c00000},
        {0x3f800000, 0x3f800000}, {0x4e6e6b28, 0x4e6e6b28}, {0x7fc00000, 0x42c00000}, {0x7f800000, 0x7f800000}, {0x42c00000, 0x42c10000}, {0x3a83126f, 0x3a83126f}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("early="); say_dec(GdipGetImageHorizontalResolution(NULL, (REAL *)&h)); end_line();
    token = gp_start();
    say("null="); say_dec(GdipGetImageHorizontalResolution(NULL, (REAL *)&h)); say(" "); say_dec(GdipGetImageVerticalResolution(NULL, NULL));
    say(" "); say_dec(GdipBitmapSetResolution(NULL, 0x42c00000, 0x42c00000)); end_line();
    gp_flush();
    for (k = 0; k < sizeof fs / sizeof fs[0]; k++) {
        void *stream = SHCreateMemStream(fs[k].data, fs[k].size);
        image = NULL;
        s = GdipCreateBitmapFromStream(stream, &image);
        say(fs[k].name); say(" load="); say_dec(s);
        if (s == 0) { read(image); GdipDisposeImage(image); }
        end_line();
        gp_flush();
    }
    GdipCreateBitmapFromScan0(4, 4, 0, 0x26200a, NULL, &image);
    say("made"); say(" null="); say_dec(GdipGetImageHorizontalResolution(image, NULL)); read(image); end_line();
    for (k = 0; k < sizeof sets / sizeof sets[0]; k++) {

        say("set "); say_hex(sets[k][0]); say(" "); say_hex(sets[k][1]);
        s = GdipBitmapSetResolution(image, sets[k][0], sets[k][1]);
        say(" s="); say_dec(s); read(image);
        clone = NULL;
        if (GdipCloneImage(image, &clone) == 0) { say(" clone"); read(clone); GdipDisposeImage(clone); }
        end_line();
        gp_flush();
    }
    {
        BITMAPDATA data;
        int rect[4] = {0, 0, 4, 4};
        GPOBJ one = NULL, two = NULL;
        GdipCreateBitmapFromScan0(4, 4, 0, 0x26200a, NULL, &one);
        GdipBitmapSetResolution(one, 0x42900000, 0x42900000);
        GdipCloneImage(one, &two);
        s = GdipBitmapSetResolution(two, 0x43960000, 0x43960000);
        say("apart s="); say_dec(s); read(one); say(" two"); read(two); end_line();
        s = GdipBitmapSetResolution(one, 0x43480000, 0x43480000);
        say("apart2 s="); say_dec(s); read(one); say(" two"); read(two); end_line();
        s = GdipBitmapLockBits(one, rect, 1, 0x26200a, &data);
        say("lock="); say_dec(s);
        s = GdipBitmapSetResolution(one, 0x42900000, 0x42900000);
        say(" set="); say_dec(s); read(one); GdipBitmapUnlockBits(one, &data); say(" after"); read(one); end_line();
    }
    for (k = 0; k < 4; k++) {
        static const int pick[] = {13, 2, 13, 2};
        void *stream = SHCreateMemStream(fs[pick[k]].data, fs[pick[k]].size);
        GPOBJ one = NULL, two = NULL;
        GdipCreateBitmapFromStream(stream, &one);
        GdipCloneImage(one, &two);
        s = GdipBitmapSetResolution(k < 2 ? one : two, 0x43960000, 0x43960000);
        say("loaded s="); say_dec(s); read(one); say(" two"); read(two); end_line();
        gp_flush();
        GdipDisposeImage(one);
        GdipDisposeImage(two);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
