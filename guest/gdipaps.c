/* GdipAddPathString の道の点。 */
#include "gdiplus.h"
#include "gdipfam.h"
int _fltused;
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathString(GPOBJ path, const U16 *text, int length, GPOBJ family, int style, float size, const float *rect, GPOBJ format);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, float *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
static GPOBJ fmt;
static void run(const char *name, GPOBJ family, const U16 *text, int style, float size, float x, float y, float w, float h) {
    GPOBJ path = 0; static float pts[2000]; static unsigned char types[1000]; int n = 0, i; float rect[4] = {x, y, w, h};
    GdipCreatePath(0, &path);
    SetLastError(MARK); say(name); say(" "); say_status(GdipAddPathString(path, text, -1, family, style, size, rect, fmt));
    GdipGetPointCount(path, &n); say(" "); say_dec(n); end_line();
    if (n > 0 && n <= 400) {
        GdipGetPathPoints(path, pts, n); GdipGetPathTypes(path, types, n);
        for (i = 0; i < n; i++) { say("q "); say_words((const DWORD *)&pts[i * 2], 2); say(" "); say_dec(types[i]); end_line(); }
    }
    GdipDeletePath(path); gp_flush();
}
void entry(void) {
    DWORD token = gp_start();
    GPOBJ gothic = 0, verdana = 0, segoe = 0, typo = 0;
    static const U16 NAME[] = u"MS Gothic", VERDANA[] = u"Verdana", SEGOE[] = u"Segoe UI", A[] = u"A", O[] = u"o", KA[] = {0x3042, 0}, AI[] = u"Ai", SP[] = u"A i", NL[] = u"i\ni", NONE[] = u"", G[] = u"g";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipaps: start"); end_line();
    GdipCreateFontFamilyFromName(NAME, 0, &gothic);
    GdipCreateFontFamilyFromName(VERDANA, 0, &verdana);
    GdipCreateFontFamilyFromName(SEGOE, 0, &segoe);
    GdipStringFormatGetGenericTypographic(&typo);
    run("a", gothic, A, 0, 256, 0, 0, 0, 0);
    run("o", gothic, O, 0, 256, 0, 0, 0, 0);
    run("ka", gothic, KA, 0, 256, 0, 0, 0, 0);
    run("ai", gothic, AI, 0, 100, 10, 20, 0, 0);
    run("sp", gothic, SP, 0, 256, 0, 0, 0, 0);
    run("nl", gothic, NL, 0, 256, 0, 0, 0, 0);
    run("rect", gothic, A, 0, 256, 5, 7, 1000, 1000);
    run("g1007", gothic, A, 0, 100.7f, 0, 0, 0, 0);
    run("frac", gothic, A, 0, 256, 3.3f, 7.7f, 0, 0);
    run("v", verdana, A, 0, 2048, 0, 0, 0, 0);
    run("vo", verdana, O, 0, 2048, 0, 0, 0, 0);
    run("v100", verdana, A, 0, 100, 0, 0, 0, 0);
    run("vo33", verdana, O, 0, 33.3f, 1.25f, 2.5f, 0, 0);
    run("s", segoe, A, 0, 2048, 0, 0, 0, 0);
    run("so", segoe, O, 0, 2048, 0, 0, 0, 0);
    run("s48", segoe, O, 0, 48, 7, 9, 0, 0);
    run("gg", gothic, G, 0, 256, 0, 0, 0, 0);
    run("vg", verdana, G, 0, 2048, 0, 0, 0, 0);
    run("sg", segoe, G, 0, 37.5f, 0, 0, 0, 0);
    run("none", gothic, NONE, 0, 256, 0, 0, 0, 0);
    fmt = typo;
    run("typo", gothic, A, 0, 256, 0, 0, 0, 0);
    run("typov", verdana, O, 0, 2048, 0, 0, 0, 0);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
