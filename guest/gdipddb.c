/*
 * 装置のビットマップを選んだメモリ DC と、ウィンドウの DC への GDI+ の塗り・線・文字の画素を、DC の切り抜きのある
 * ときと無いときで出す。下地は DIB から BitBlt で置き、描いた後に DIB へ BitBlt で読み戻して比べる。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);
IMPORT void *WINAPI GetDC(void *window);
IMPORT int WINAPI ReleaseDC(void *window, void *dc);
IMPORT void *WINAPI CreateCompatibleBitmap(void *dc, int width, int height);
IMPORT int WINAPI BitBlt(void *dc, int x, int y, int w, int h, void *from, int fx, int fy, DWORD rop);
IMPORT void *WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI SelectClipRgn(void *dc, void *region);
IMPORT void *WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *name, DWORD style, int x, int y, int w, int h, void *parent, void *menu, void *instance, void *param);
IMPORT DWORD WINAPI GdipCreateFromHWND(void *window, GPOBJ *made);
IMPORT int WINAPI ShowWindow(void *window, int how);
IMPORT DWORD WINAPI RegisterClassA(const void *wc);
IMPORT int WINAPI DefWindowProcA(void *window, DWORD msg, DWORD wp, DWORD lp);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ brush, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipCreateLineBrushI(const int *from, const int *to, DWORD first, DWORD second, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, REAL angle, int order);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
static DWORD paint(GPOBJ g, int k, GPOBJ brush, GPOBJ pen, GPOBJ font, GPOBJ format) {
    static const REAL AT[4] = {0, 0, 0, 0};
    if (k == 0) return GdipFillRectangleI(g, brush, 3, 3, 20, 10);
    if (k == 1) return GdipDrawLineI(g, pen, 1, 2, 28, 17);
    if (k >= 8) {
        static const int FROM[2] = {3, 3}, TO[2] = {23, 3};
        static DWORD cells[4] = {0xffff0000, 0xff00ff00, 0xff0000ff, 0xff808080};
        GPOBJ other = 0, image = 0;
        if (k == 8) { GdipSetSmoothingMode(g, 4); return GdipFillRectangleI(g, brush, 3, 3, 20, 10); }
        if (k == 9) return GdipFillRectangle(g, brush, 0x40600000, 0x40600000, 0x41a00000, 0x41200000);
        if (k == 10) { GdipCreateLineBrushI(FROM, TO, 0xffff0000, 0xff0000ff, 0, &other); return GdipFillRectangleI(g, other, 3, 3, 20, 10); }
        if (k == 11) {
            GdipCreateBitmapFromScan0(2, 2, 8, 0x26200a, (PIXEL_BYTE *)cells, &image);
            GdipCreateTexture(image, 0, &other);
            return GdipFillRectangleI(g, other, 3, 3, 20, 10);
        }
        if (k == 12) return GdipFillRectangleI(g, brush, 0, 0, 40, 40);
        if (k == 13) { GdipRotateWorldTransform(g, 0x41f00000, 0); return GdipFillRectangleI(g, brush, 3, 3, 20, 10); }
        if (k == 14) { GdipCreateHatchBrush(2, 0xffff0000, 0xff00ff00, &other); return GdipFillRectangleI(g, other, 3, 3, 20, 10); }
        GdipSetPageScale(g, 0x40000000);
        return GdipFillRectangleI(g, brush, 1, 1, 10, 8);
    }
    GdipSetTextRenderingHint(g, k - 2);
    return GdipDrawString(g, u"Ag", -1, font, AT, format, brush);
}
void entry(void) {
    static const DWORD BACKS[4] = {0, 0x00336699, 0xff336699, 0x80336699};
    static const DWORD COLORS[4] = {0xffff0000, 0x80ff0000, 0x01ff0000, 0x00ff0000};
    DWORD token; int b, c, i, k;
    GPOBJ family = 0, font = 0, format = 0;
    void *dc, *bits, *bitmap;
    DWORD info[11];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 11; i++) info[i] = 0;
    info[0] = 40; info[1] = 32; info[2] = (DWORD)-32; info[3] = 1 | 32 << 16;
    info[2] = (DWORD)-32;
    dc = CreateCompatibleDC(0);
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41600000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    /* 初めの文章が最後のエラーを 0 にする違いは DC と関係が無いので、下地の外で先に一度置く */
    {
        static const REAL AT[4] = {0, 0, 0, 0};
        GPOBJ image = 0, g = 0, brush = 0;
        static DWORD spare[32 * 32];
        GdipCreateBitmapFromScan0(32, 32, 128, 0x22009, (PIXEL_BYTE *)spare, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipCreateSolidFill(0xff000000, &brush);
        GdipDrawString(g, u"Ag", -1, font, AT, format, brush);
    }
    {
        static DWORD wc[10];
        void *screen = GetDC(0);
        void *stage = CreateCompatibleDC(screen);
        void *window;
        wc[1] = (DWORD)DefWindowProcA;
        wc[9] = (DWORD)"probe";
        RegisterClassA(wc);
        window = CreateWindowExA(0, "probe", "probe", 0x00cf0000u, 0, 0, 200, 200, 0, 0, 0, 0);
        void *ddb = CreateCompatibleBitmap(screen, 32, 32);
        void *clip = CreateRectRgn(5, 4, 18, 12);
        ShowWindow(window, 5);
        int where;
        bitmap = CreateDIBSection(0, info, 0, &bits, 0, 0);
        SelectObject(dc, bitmap);
        SelectObject(stage, ddb);
        SetLastError(MARK);
        for (where = 0; where < 5; where++)
        for (b = 0; b < 2; b++) for (c = 0; c < 2; c++) for (k = 0; k < 16; k++) {
            GPOBJ g = 0, brush = 0, pen = 0;
            DWORD st = 0, st2 = 0;
            DWORD *px = (DWORD *)bits;
            void *onto = where < 2 ? stage : GetDC(window);
            for (i = 0; i < 1024; i++) px[i] = BACKS[b * 2] + (i % 7) * 0x010203;
            SelectClipRgn(onto, 0);
            BitBlt(onto, 0, 0, 32, 32, dc, 0, 0, 0x00cc0020);
            if (where == 1 || where == 4) SelectClipRgn(onto, clip);
            GdipCreateSolidFill(COLORS[c], &brush);
            GdipCreatePen1(COLORS[c], 0x3f800000, 0, &pen);
            st = where == 3 ? GdipCreateFromHWND(window, &g) : GdipCreateFromHDC(onto, &g);
            st2 = paint(g, k, brush, pen, font, format);
            GdipDeleteGraphics(g);
            SelectClipRgn(onto, 0);
            for (i = 0; i < 1024; i++) px[i] = 0;
            BitBlt(dc, 0, 0, 32, 32, onto, 0, 0, 0x00cc0020);
            if (where >= 2) ReleaseDC(window, onto);
            {
                DWORD sum = 2166136261u;
                for (i = 0; i < 1024; i++) sum = (sum ^ px[i]) * 16777619u;
                say("r "); say_hex(where << 12 | b << 8 | c << 4 | k); say(" "); say_status(st); say(" "); say_status(st2); say(" "); say_hex(sum);
                say(" "); say_hex(px[5 * 32 + 6]); say(" "); say_hex(px[2 * 32 + 1]); end_line();
                if (where == 1 && b == 1 && c == 0 && k == 0) {
                    for (i = 0; i < 256; i++) { say("p "); say_hex(i); say(" "); say_hex(px[i]); end_line(); }
                }
            }
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
