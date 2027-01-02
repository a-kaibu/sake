/* GdipGetImageThumbnail の大きさと画素と性質。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipGetImageThumbnail(GPOBJ image, DWORD w, DWORD h, GPOBJ *thumb, void *callback, void *data);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *w);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *h);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *f);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *f);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, void *guid);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, float *r);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, float *r);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, float x, float y);

static void thumb(GPOBJ image, DWORD w, DWORD h) {
    GPOBJ made = 0; DWORD s, a = 0, b = 0, f = 0, c = 0; int x, y;
    SetLastError(MARK);
    made = (GPOBJ)0x1234; s = GdipGetImageThumbnail(image, w, h, &made, 0, 0);
    say("t "); say_dec(w); say(" "); say_dec(h); say(" "); say_status(s);
    if (s) { say(made == (GPOBJ)0x1234 ? " kept" : made ? " other" : " null"); }
    if (!s) {
        GdipGetImageWidth(made, &a); GdipGetImageHeight(made, &b); GdipGetImagePixelFormat(made, &f);
        say(" "); say_dec(a); say(" "); say_dec(b); say(" "); say_hex(f);
        if (a <= 8 && b <= 8) for (y = 0; y < (int)b; y++) for (x = 0; x < (int)a; x++) { GdipBitmapGetPixel(made, x, y, &c); say(" "); say_hex(c); }
        GdipDisposeImage(made);
    }
    end_line(); gp_flush();
}

static void about(GPOBJ image) {
    DWORD flags = 0, guid[4] = {0}; float x = 0, y = 0;
    GdipGetImageFlags(image, &flags); GdipGetImageRawFormat(image, guid); GdipGetImageHorizontalResolution(image, &x); GdipGetImageVerticalResolution(image, &y);
    say_hex(flags); say(" "); say_words(guid, 4); say_words((const DWORD *)&x, 1); say_words((const DWORD *)&y, 1); end_line(); gp_flush();
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ big = 0, h = 0, rgb = 0, made = 0; int x, y;
    static const DWORD SIZES[][2] = {{4, 3}, {3, 2}, {5, 7}, {1, 1}, {8, 6}, {7, 5}, {0, 0}, {4, 0}, {0, 3}, {200, 2}, {16, 12}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(8, 6, 0, ARGB, 0, &big);
    for (y = 0; y < 6; y++) for (x = 0; x < 8; x++) GdipBitmapSetPixel(big, x, y, 0xff000000u | (x * 32) << 16 | (y * 40) << 8 | ((x + y) & 1) * 255);
    for (x = 0; x < 11; x++) thumb(big, SIZES[x][0], SIZES[x][1]);
    for (y = 0; y < 6; y++) for (x = 0; x < 8; x++) GdipBitmapSetPixel(big, x, y, (DWORD)(x * 36) << 24 | 0x80c040);
    thumb(big, 4, 3); thumb(big, 3, 5); thumb(big, 8, 6); thumb(big, 5, 4);
    GdipCreateBitmapFromScan0(5, 3, 0, RGB32, 0, &rgb);
    for (y = 0; y < 3; y++) for (x = 0; x < 5; x++) GdipBitmapSetPixel(rgb, x, y, 0xff000000u | (x * 50) << 16 | (y * 90) << 8);
    thumb(rgb, 7, 5); thumb(rgb, 2, 2);
    about(big); GdipBitmapSetResolution(big, 200, 50); GdipGetImageThumbnail(big, 2, 2, &made, 0, 0); about(made);
    GdipGetImageThumbnail(big, 0, 0, &h, 0, 0); about(h);
    SetLastError(MARK); say("tnull "); say_status(GdipGetImageThumbnail(0, 1, 1, &h, 0, 0)); say(" "); say_status(GdipGetImageThumbnail(big, 1, 1, 0, 0, 0)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
