/* GdipAddPathString の揃え。 */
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
IMPORT DWORD WINAPI GdipCreateStringFormat(int flags, unsigned short language, GPOBJ *format);
IMPORT DWORD WINAPI GdipSetStringFormatAlign(GPOBJ format, int align);
IMPORT DWORD WINAPI GdipSetStringFormatLineAlign(GPOBJ format, int align);
IMPORT DWORD WINAPI GdipCloneStringFormat(GPOBJ format, GPOBJ *made);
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
static GPOBJ aligned(GPOBJ from, int align, int line) {
    GPOBJ made = 0;
    if (from) GdipCloneStringFormat(from, &made); else GdipCreateStringFormat(0, 0, &made);
    GdipSetStringFormatAlign(made, align); GdipSetStringFormatLineAlign(made, line);
    return made;
}
void entry(void) {
    DWORD token = gp_start();
    GPOBJ gothic = 0, verdana = 0, typo = 0;
    static const U16 NAME[] = u"MS Gothic", VERDANA[] = u"Verdana", A[] = u"A", O[] = u"o", NL[] = u"i\no\nA", KA[] = {0x3042, 0};
    int a, b;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipapa: start"); end_line();
    GdipCreateFontFamilyFromName(NAME, 0, &gothic);
    GdipCreateFontFamilyFromName(VERDANA, 0, &verdana);
    GdipStringFormatGetGenericTypographic(&typo);
    for (a = 0; a < 3; a++)
    for (b = 0; b < 3; b++) {
        fmt = aligned(0, a, b);
        say("f "); say_dec(a); say(" "); say_dec(b); end_line();
        run("box", gothic, A, 0, 100, 10, 20, 301, 203);
        run("pt", gothic, A, 0, 100, 301, 203, 0, 0);
    }
    fmt = aligned(0, 1, 1);
    run("nl", gothic, NL, 0, 77.3f, 1.5f, 2.5f, 999.5f, 777.25f);
    run("v", verdana, A, 0, 33.3f, 0, 0, 200, 100);
    run("vo", verdana, O, 0, 2048, 0, 0, 5000, 5000);
    run("ka", gothic, KA, 0, 48, 100, 100, 0, 0);
    run("wide", gothic, A, 0, 100, 0, 0, 301, 0);
    run("tall", gothic, A, 0, 100, 0, 0, 0, 203);
    fmt = aligned(0, 2, 2);
    run("nlf", gothic, NL, 0, 77.3f, 1.5f, 2.5f, 999.5f, 777.25f);
    run("vf", verdana, A, 0, 33.3f, 7, 9, 0, 0);
    fmt = aligned(typo, 1, 1);
    run("tc", gothic, A, 0, 100, 10, 20, 301, 203);
    run("tv", verdana, A, 0, 100, 10, 20, 301, 203);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
