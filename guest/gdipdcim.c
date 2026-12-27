/*
 * メモリ DC とウィンドウの DC への GdipDrawImage の画素を、補間の種類と DC の切り抜きを変えて出す。
 * 下地は DIB から BitBlt で置き、描いた後に DIB へ BitBlt で読み戻して比べる。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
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
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, REAL angle, int order);
IMPORT DWORD WINAPI GdipDrawImageI(GPOBJ g, GPOBJ image, int x, int y);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);
static DWORD cells[35];
static DWORD paint(GPOBJ g, int k, GPOBJ image) {
    static const int MODES[6] = {5, 5, 3, 4, 6, 7};
    if (k == 0) return GdipDrawImageI(g, image, 3, 3);
    if (k <= 6) { GdipSetInterpolationMode(g, MODES[k - 1]); return GdipDrawImageRectI(g, image, 3, 2, 17, 13); }
    if (k == 7) { GdipSetCompositingMode(g, 1); GdipSetInterpolationMode(g, 7); return GdipDrawImageRectI(g, image, 3, 2, 17, 13); }
    if (k == 8) { GdipRotateWorldTransform(g, 0x41f00000, 0); return GdipDrawImageRectI(g, image, 6, 1, 14, 10); }
    return GdipDrawImageRectI(g, image, -4, -3, 25, 30);
}
void entry(void) {
    static const DWORD BACKS[4] = {0, 0x00336699, 0xff336699, 0x80336699};
        DWORD token; int b, i, k;
    GPOBJ image = 0;
    void *dc, *bits, *bitmap;
    DWORD info[11];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 11; i++) info[i] = 0;
    info[0] = 40; info[1] = 32; info[2] = (DWORD)-32; info[3] = 1 | 32 << 16;
    info[2] = (DWORD)-32;
    dc = CreateCompatibleDC(0);
    for (i = 0; i < 35; i++) cells[i] = 0xff000000u + (DWORD)i * 0x00050b13u - ((DWORD)(i % 4) << 30);
    GdipCreateBitmapFromScan0(7, 5, 28, 0x26200a, (PIXEL_BYTE *)cells, &image);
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
        for (b = 0; b < 2; b++) for (k = 0; k < 10; k++) {
            GPOBJ g = 0;
            DWORD st = 0, st2 = 0;
            DWORD *px = (DWORD *)bits;
            void *onto = where < 2 ? stage : GetDC(window);
            for (i = 0; i < 1024; i++) px[i] = BACKS[b * 2] + (i % 7) * 0x010203;
            SelectClipRgn(onto, 0);
            BitBlt(onto, 0, 0, 32, 32, dc, 0, 0, 0x00cc0020);
            if (where == 1 || where == 4) SelectClipRgn(onto, clip);
            st = where == 3 ? GdipCreateFromHWND(window, &g) : GdipCreateFromHDC(onto, &g);
            st2 = paint(g, k, image);
            GdipDeleteGraphics(g);
            SelectClipRgn(onto, 0);
            for (i = 0; i < 1024; i++) px[i] = 0;
            BitBlt(dc, 0, 0, 32, 32, onto, 0, 0, 0x00cc0020);
            if (where >= 2) ReleaseDC(window, onto);
            {
                DWORD sum = 2166136261u;
                for (i = 0; i < 1024; i++) sum = (sum ^ px[i]) * 16777619u;
                say("r "); say_hex(where << 12 | b << 8 | k); say(" "); say_status(st); say(" "); say_status(st2); say(" "); say_hex(sum);
                say(" "); say_hex(px[5 * 32 + 6]); say(" "); say_hex(px[2 * 32 + 1]); end_line();
                if (where == 1 && b == 1 && k == 6) {
                    for (i = 0; i < 256; i++) { say("p "); say_hex(i); say(" "); say_hex(px[i]); end_line(); }
                }
            }
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
