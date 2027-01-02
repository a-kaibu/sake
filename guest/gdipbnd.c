/* GdipGetPathWorldBounds, GdipGetImageBounds, GdipIsVisiblePathPoint. */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, float a, float b, float c, float d);
IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, float a, float b, float c, float d, float e, float f, float g, float h);
IMPORT DWORD WINAPI GdipAddPathEllipse(GPOBJ path, float a, float b, float c, float d);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, float a, float b, float c, float d);
IMPORT DWORD WINAPI GdipCreateMatrix2(float a, float b, float c, float d, float e, float f, GPOBJ *m);
IMPORT DWORD WINAPI GdipGetPathWorldBounds(GPOBJ path, float *rect, GPOBJ matrix, GPOBJ pen);
IMPORT DWORD WINAPI GdipGetImageBounds(GPOBJ image, float *rect, int *unit);
IMPORT DWORD WINAPI GdipStartPathFigure(GPOBJ path);

static void rect(const char *name, DWORD s, const float *r) {
    say(name); say(" "); say_status(s); say_words((const DWORD *)r, 4); end_line(); gp_flush();
}

static void bounds(const char *name, GPOBJ path, GPOBJ matrix) {
    float r[4] = {-1, -1, -1, -1};
    SetLastError(MARK);
    rect(name, GdipGetPathWorldBounds(path, r, matrix, 0), r);
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ p = 0, m = 0, m2 = 0, image = 0;
    float r[4] = {0, 0, 0, 0};
    int unit = 99;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateMatrix2(2, 0, 0, 3, 5, 7, &m);
    GdipCreateMatrix2(0.8f, 0.6f, -0.6f, 0.8f, 1.25f, -3.5f, &m2);
    GdipCreatePath(0, &p); bounds("empty", p, 0); bounds("emptym", p, m);
    GdipAddPathLine(p, 3, 4, 1.5f, 9); bounds("line", p, 0); bounds("linem", p, m); bounds("liner", p, m2);
    GdipCreatePath(0, &p); GdipAddPathBezier(p, 0, 0, 10, 20, 30, -20, 40, 0); bounds("bez", p, 0); bounds("bezm", p, m); bounds("bezr", p, m2);
    GdipCreatePath(0, &p); GdipAddPathBezier(p, 1.5f, 2.25f, 100.5f, 3.75f, -50.25f, 60.5f, 33.25f, 7.125f); bounds("bez2", p, 0); bounds("bez2r", p, m2);
    GdipCreatePath(0, &p); GdipAddPathEllipse(p, 2, 3, 40, 20); bounds("ell", p, 0); bounds("ellr", p, m2);
    GdipCreatePath(0, &p); GdipAddPathRectangle(p, 2, 3, 40, 20); bounds("rec", p, 0); bounds("recm", p, m); bounds("recr", p, m2);
    GdipStartPathFigure(p); GdipAddPathRectangle(p, -7, -9, 1, 1); bounds("two", p, 0);
    GdipCreatePath(0, &p); GdipAddPathRectangle(p, 5, 6, 0, 0); bounds("dot", p, 0);
    GdipCreatePath(0, &p); GdipAddPathRectangle(p, -5, -6, 3, 4); bounds("neg", p, 0);
    SetLastError(MARK); say("nullrect "); say_status(GdipGetPathWorldBounds(p, 0, 0, 0)); say_status(GdipGetPathWorldBounds(0, r, 0, 0)); end_line();
    GdipCreateBitmapFromScan0(7, 5, 0, 0x26200a, 0, &image);
    SetLastError(MARK); { DWORD s = GdipGetImageBounds(image, r, &unit); rect("image", s, r); } say_dec((DWORD)unit); end_line();
    say_status(GdipGetImageBounds(image, 0, &unit)); say_status(GdipGetImageBounds(image, r, 0)); say_status(GdipGetImageBounds(0, r, &unit)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
