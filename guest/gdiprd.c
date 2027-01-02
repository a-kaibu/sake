/* GdipAddPathRectangles と GdipCreateBitmapFromGdiDib。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathRectangles(GPOBJ path, const float *rects, int count);
IMPORT DWORD WINAPI GdipAddPathRectanglesI(GPOBJ path, const int *rects, int count);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, float *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipCreateBitmapFromGdiDib(const void *info, void *data, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *value);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, void *guid);
static void pixels(GPOBJ image, int w, int h) {
    DWORD c; int x, y;
    for (y = 0; y < h; y++) for (x = 0; x < w; x++) { c = 0x1234; GdipBitmapGetPixel(image, x, y, &c); say(" "); say_hex(c); }
}

static void path(const char *name, DWORD status, GPOBJ p) {
    int n = -1, i; float pts[60]; unsigned char types[30];
    say(name); say(" "); say_status(status); GdipGetPointCount(p, &n); say(" "); say_dec(n);
    if (n > 0 && n <= 30) {
        GdipGetPathPoints(p, pts, n); GdipGetPathTypes(p, types, n); say_words((const DWORD *)pts, n * 2);
        for (i = 0; i < n; i++) { say(" "); say_dec(types[i]); }
    }
    end_line(); gp_flush();
}

static void dib(const char *name, int width, int height, int bpp, DWORD compression, const DWORD *colors, int used) {
    static DWORD info[10 + 256]; static unsigned char data[64]; GPOBJ image = 0; int i; DWORD s, f = 0, g = 0;
    for (i = 0; i < 10 + 256; i++) info[i] = 0;
    info[0] = 40; info[1] = width; info[2] = height; info[3] = 1 | (bpp << 16); info[4] = compression; info[8] = used;
    for (i = 0; i < used; i++) info[10 + i] = colors[i];
    for (i = 0; i < 64; i++) data[i] = (unsigned char)(i * 7 + 3);
    SetLastError(MARK);
    s = GdipCreateBitmapFromGdiDib(info, data, &image); say(name); say(" "); say_status(s);
    if (!s) {
        GdipGetImagePixelFormat(image, &f); GdipGetImageFlags(image, &g); say(" "); say_hex(f); say(" "); say_hex(g);
        pixels(image, width < 4 ? width : 4, (height < 0 ? -height : height) < 2 ? 1 : 2);
        if (bpp <= 8) {
            static DWORD pal[260]; int bytes = -1; DWORD guid[4] = {0};
            GdipGetImagePaletteSize(image, &bytes); say(" pal "); say_dec(bytes);
            if (bytes > 0 && bytes <= (int)sizeof pal) { say_status(GdipGetImagePalette(image, pal, bytes)); say_words(pal, 6); }
            GdipGetImageRawFormat(image, guid); say(" raw "); say_hex(guid[0]);
        }
        data[0] ^= 0xff; data[1] ^= 0xff; say(" after"); pixels(image, 2, 1);
        GdipDisposeImage(image);
    }
    end_line(); gp_flush();
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ plain = 0, p = 0;
    static const float R[8] = {1, 2, 10, 5, 20, 3, 4, 6};
    static const float NEG[4] = {5, 5, -2, 3};
    static const float ZERO[4] = {5, 5, 0, 3};
    static const int RI[8] = {1, 2, 10, 5, 20, 3, 4, 6};
    static const DWORD COLORS[4] = {0x000000ff, 0x0000ff00, 0x00ff0000, 0x00808080};
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    GdipCreatePath(0, &p); path("rects", GdipAddPathRectangles(p, R, 2), p); path("again", GdipAddPathRectanglesI(p, RI, 1), p); GdipDeletePath(p);
    GdipCreatePath(0, &p); path("neg", GdipAddPathRectangles(p, NEG, 1), p); path("zerow", GdipAddPathRectangles(p, ZERO, 1), p); path("count0", GdipAddPathRectangles(p, R, 0), p);
    SetLastError(MARK); path("countneg", GdipAddPathRectangles(p, R, -1), p); path("nullr", GdipAddPathRectangles(p, 0, 1), p); say("nullp "); say_status(GdipAddPathRectangles(0, R, 1)); end_line(); gp_flush();

    dib("d24", 3, 2, 24, 0, 0, 0); dib("d24top", 3, -2, 24, 0, 0, 0); dib("d32", 2, 2, 32, 0, 0, 0); dib("d8", 4, 2, 8, 0, COLORS, 4); dib("d4", 4, 2, 4, 0, COLORS, 4); dib("d1", 4, 2, 1, 0, COLORS, 2);
    dib("d16", 4, 2, 16, 0, 0, 0); dib("bits16", 4, 2, 16, 3, COLORS, 3); dib("wide0", 0, 2, 24, 0, 0, 0);
    dib("high0", 2, 0, 24, 0, 0, 0); dib("d2", 4, 2, 2, 0, COLORS, 4); dib("d48", 2, 2, 48, 0, 0, 0); dib("d8all", 4, 2, 8, 0, 0, 0); dib("d4all", 4, 2, 4, 0, 0, 0);
    say("dnull "); say_status(GdipCreateBitmapFromGdiDib(0, (void *)COLORS, &plain)); say(" "); say_status(GdipCreateBitmapFromGdiDib(COLORS, 0, &plain)); say(" "); say_status(GdipCreateBitmapFromGdiDib(COLORS, (void *)COLORS, 0)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
