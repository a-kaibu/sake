/* GdipGetImageRawFormat と GdipGetDpiX と Y。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipLoadImageFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, DWORD x, DWORD y);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHDC(void *hdc, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHWND(void *hwnd, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateBitmapFromGraphics(int w, int h, GPOBJ g, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateBitmapFromHBITMAP(void *bitmap, void *palette, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetDpiX(GPOBJ g, DWORD *v);
IMPORT DWORD WINAPI GdipGetDpiY(GPOBJ g, DWORD *v);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);
IMPORT void *WINAPI GetDC(void *hwnd);
IMPORT void *WINAPI CreateCompatibleDC(void *hdc);
IMPORT void *WINAPI CreateCompatibleBitmap(void *hdc, int w, int h);
IMPORT void *WINAPI SelectObject(void *hdc, void *o);
IMPORT void *WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *name, DWORD style, int x, int y, int w, int h, void *parent, void *menu, void *module, void *param);
IMPORT int WINAPI SetMapMode(void *hdc, int mode);
#include "wicfiles.h"
#include "gdipimages.h"


static void raw(const char *name, GPOBJ image) {
    DWORD v[4] = {0, 0, 0, 0}, s;
    SetLastError(MARK);
    s = GdipGetImageRawFormat(image, v);
    say(name); say(" raw "); say_status(s); say(" "); say_hex(v[0]); end_line(); gp_flush();
}

static void dpi(const char *name, GPOBJ g) {
    DWORD x = 0, y = 0;
    SetLastError(MARK);
    say(name); say(" dpi "); say_status(GdipGetDpiX(g, &x)); say(" "); say_hex(x); say(" "); say_status(GdipGetDpiY(g, &y)); say(" "); say_hex(y); end_line(); gp_flush();
}

void entry(void) {
    DWORD token = gp_start(), i, at_ = 0;
    GPOBJ image = 0, g = 0, made = 0;
    void *screen, *memory, *bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof files / sizeof files[0]; i++) {
        void *stream = SHCreateMemStream(small + at_, files[i].size);
        at_ += files[i].size;
        if (GdipLoadImageFromStream(stream, &image) != 0) continue;
        GdipImageRotateFlip(image, 0); raw(files[i].name, image);
        GdipImageRotateFlip(image, 1); raw(" turned", image);
        GdipDisposeImage(image);
        stream = SHCreateMemStream(small + at_ - files[i].size, files[i].size);
        GdipLoadImageFromStream(stream, &image);
        GdipImageRotateFlip(image, 4); raw(" flipped", image);
        GdipDisposeImage(image);
    }
    screen = GetDC(0);
    memory = CreateCompatibleDC(screen);
    bitmap = CreateCompatibleBitmap(screen, 8, 8);
    SelectObject(memory, bitmap);
    GdipCreateBitmapFromHBITMAP(CreateCompatibleBitmap(screen, 4, 4), 0, &image); raw("hbitmap", image);
    GdipCreateFromHDC(screen, &g); dpi("screen", g);
    image = 0; GdipCreateBitmapFromGraphics(4, 4, g, &image); raw("fromgraphics", image);
    GdipDeleteGraphics(g);
    GdipCreateFromHDC(memory, &g); dpi("memory", g); GdipDeleteGraphics(g);
    SetMapMode(memory, 6);
    GdipCreateFromHDC(memory, &g); dpi("mapped", g); GdipDeleteGraphics(g);
    GdipCreateFromHWND(0, &g); dpi("hwnd0", g); GdipDeleteGraphics(g);
    GdipCreateFromHWND(CreateWindowExA(0, "STATIC", "w", 0, 0, 0, 40, 40, 0, 0, 0, 0), &g); dpi("window", g); GdipDeleteGraphics(g);
    GdipCreateFromHDC(screen, &g);
    dpi("null", 0);
    say_status(GdipGetDpiX(g, 0)); say_status(GdipGetDpiY(g, 0)); end_line();
    GdipDeleteGraphics(g);
    image = new_bitmap(4, 4, ARGB);
    say_status(GdipGetImageRawFormat(image, 0)); say_status(GdipGetImageRawFormat(0, &i)); end_line();
    image = new_bitmap(4, 4, ARGB);
    GdipBitmapSetResolution(image, 0x42c80000, 0x43480000);
    GdipGetImageGraphicsContext(image, &g); dpi("res100x200", g);
    GdipBitmapSetResolution(image, 0x43960000, 0x43960000); dpi("after", g);
    made = 0; GdipCreateBitmapFromGraphics(4, 4, g, &made); raw("fromimagegraphics", made);
    GdipDeleteGraphics(g);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
