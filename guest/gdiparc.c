#include "gdiplus.h"
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *n);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, DWORD *pts, int n);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int n);
IMPORT DWORD WINAPI GdipStartPathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigures(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipAddPathLineI(GPOBJ path, int a, int b, int c, int d);
IMPORT DWORD WINAPI GdipAddPathLine2(GPOBJ path, const DWORD *p, int n);
IMPORT DWORD WINAPI GdipAddPathLine2I(GPOBJ path, const int *p, int n);
IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h);
IMPORT DWORD WINAPI GdipAddPathBezierI(GPOBJ path, int a, int b, int c, int d, int e, int f, int g, int h);
IMPORT DWORD WINAPI GdipAddPathBeziers(GPOBJ path, const DWORD *p, int n);
IMPORT DWORD WINAPI GdipAddPathBeziersI(GPOBJ path, const int *p, int n);
IMPORT DWORD WINAPI GdipAddPathRectangleI(GPOBJ path, int x, int y, int w, int h);
static GPOBJ path;
static void dump(DWORD id, DWORD st) {
    int n = -1, i;
    static DWORD pts[128];
    static unsigned char types[64];
    say("p "); say_hex(id); say(" "); say_hex(st);
    GdipGetPointCount(path, &n);
    say(" "); say_hex((DWORD)n);
    if (n > 0 && n <= 64) {
        GdipGetPathPoints(path, pts, n);
        GdipGetPathTypes(path, types, n);
        for (i = 0; i < n; i++) { say(" "); say_hex(types[i]); say(":"); say_hex(pts[2 * i]); say(","); say_hex(pts[2 * i + 1]); }
    }
    end_line();
    gp_flush();
}
#define FRESH() do { if (path) GdipDeletePath(path); path = 0; GdipCreatePath(0, &path); } while (0)
IMPORT DWORD WINAPI GdipAddPathArc(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
IMPORT DWORD WINAPI GdipAddPathPie(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
IMPORT DWORD WINAPI GdipAddPathArcI(GPOBJ path, int a, int b, int c, int d, DWORD e, DWORD f);
IMPORT DWORD WINAPI GdipAddPathPieI(GPOBJ path, int a, int b, int c, int d, DWORD e, DWORD f);
static const DWORD A[60][6] = {{0x40000000, 0x40700000, 0x41ea0000, 0x41ea0000, 0x00000000, 0x42b40000},
{0x40100000, 0x40000000, 0x41920000, 0x41ea0000, 0x42340000, 0x42b40000},
{0x40880000, 0xc0000000, 0x40f80000, 0x41dc0000, 0x42b40000, 0x43340000},
{0x40400000, 0x40200000, 0x41b00000, 0x41b00000, 0x43340000, 0xc2b40000},
{0x40980000, 0xc0100000, 0x40a00000, 0x41820000, 0x43870000, 0x43b40000},
{0xbe800000, 0xc0300000, 0x40980000, 0x41980000, 0xc2b40000, 0x43c80000},
{0xc0900000, 0x40900000, 0x41680000, 0x41680000, 0x43b40000, 0xc3b40000},
{0x40000000, 0x40980000, 0x41b60000, 0x40e00000, 0x42f70000, 0x43b3c000},
{0x40980000, 0xc0a00000, 0x41e40000, 0x41960000, 0xc2340000, 0x00000000},
{0xc0800000, 0xc0880000, 0x40400000, 0x40400000, 0x00000000, 0x42b60000},
{0xc0000000, 0xbfa00000, 0x41a80000, 0x40300000, 0x00000000, 0xc2b50000},
{0x40100000, 0x00000000, 0x41800000, 0x41a60000, 0x41f00000, 0x43480000},
{0xc0000000, 0x40500000, 0x41140000, 0x41140000, 0x4393c000, 0xc2c60000},
{0x40300000, 0xc0a00000, 0x41b80000, 0x40900000, 0x42d88000, 0x43874000},
{0xbf400000, 0x3fc00000, 0x419c0000, 0x41e60000, 0xc3898000, 0x43a26000},
{0xbf800000, 0x00000000, 0x41d20000, 0x41d20000, 0xc2fa0000, 0x42fa0000},
{0xbf000000, 0xc0980000, 0x40800000, 0x41a00000, 0xc3798000, 0x41200000},
{0xc0600000, 0xbf000000, 0x41640000, 0x40800000, 0xc3ab6000, 0x4396a000},
{0xc0a00000, 0xbfe00000, 0x41080000, 0x41080000, 0xc3994000, 0x42a28000},
{0x3f800000, 0x3fa00000, 0x41740000, 0x40880000, 0x435bc000, 0x43748000},
{0xc0000000, 0xbf400000, 0x414c0000, 0x40980000, 0xc2260000, 0xc26e0000},
{0xc0a00000, 0x3fc00000, 0x41d20000, 0x41d20000, 0xc36f4000, 0xc3832000},
{0xbfa00000, 0xc0600000, 0x40100000, 0x40700000, 0x42e80000, 0x42c50000},
{0xc0100000, 0x40700000, 0x41000000, 0x41820000, 0x43210000, 0xc34cc000},
{0xc0400000, 0x3fc00000, 0x41b40000, 0x41b40000, 0x42030000, 0xc38c6000},
{0x3fa00000, 0x3fc00000, 0x410c0000, 0x40000000, 0xc2a78000, 0x434ec000},
{0xbe800000, 0xc0980000, 0x41080000, 0x40f80000, 0x422e0000, 0x43584000},
{0x40800000, 0xc0600000, 0x40500000, 0x40500000, 0xc3524000, 0xc335c000},
{0x40000000, 0xbf800000, 0x40100000, 0x41d40000, 0x43846000, 0xc27d0000},
{0xbf000000, 0x3f800000, 0x40880000, 0x40880000, 0xc385e000, 0xc33a8000},
{0x40880000, 0xbfa00000, 0x40100000, 0x40100000, 0x437f8000, 0xc1b40000},
{0x3f400000, 0x40980000, 0x41840000, 0x40c00000, 0x43714000, 0x42be8000},
{0x40800000, 0xc0400000, 0x41ec0000, 0x41640000, 0xc32d0000, 0x43724000},
{0xc0300000, 0xbe800000, 0x41140000, 0x41140000, 0x43848000, 0xc310c000},
{0xc0000000, 0xc0200000, 0x41cc0000, 0x41b00000, 0x434f0000, 0xc346c000},
{0x3f800000, 0x40200000, 0x41aa0000, 0x40900000, 0x428f0000, 0xc3afc000},
{0xc0600000, 0xc0600000, 0x40400000, 0x40400000, 0x43248000, 0xc30ac000},
{0xbfa00000, 0x3fa00000, 0x41200000, 0x41740000, 0x437ac000, 0x42cd8000},
{0xbf000000, 0x40500000, 0x40f00000, 0x41c80000, 0xc390e000, 0xc3876000},
{0xbfc00000, 0x40200000, 0x419e0000, 0x419e0000, 0x439a8000, 0x43668000},
{0x40980000, 0xc0800000, 0x412c0000, 0x410c0000, 0xc3174000, 0x43b76000},
{0xc0980000, 0xc0800000, 0x41280000, 0x41700000, 0x42c08000, 0xc3110000},
{0xc0880000, 0xc0900000, 0x40f00000, 0x40f00000, 0xc28f0000, 0xc1b40000},
{0x40500000, 0x40800000, 0x40c00000, 0x40980000, 0x412c0000, 0xc3814000},
{0x40000000, 0x3e800000, 0x41b80000, 0x41ca0000, 0x43ade000, 0x43064000},
{0x40880000, 0xc0400000, 0x41a60000, 0x41a60000, 0xc3a22000, 0xc3bee000},
{0x40200000, 0x3f000000, 0x41c20000, 0x413c0000, 0xc3a2e000, 0xc3bd2000},
{0x40900000, 0xc0800000, 0x418a0000, 0x40800000, 0xc2260000, 0xc2930000},
{0xc0400000, 0xc0800000, 0x40880000, 0x40880000, 0x42cf8000, 0x431f0000},
{0x3f400000, 0xc0900000, 0x41cc0000, 0x41cc0000, 0xc3638000, 0xc2490000},
{0x3f000000, 0xc0700000, 0x41be0000, 0x41880000, 0xc38c4000, 0x41d80000},
{0xc0980000, 0x40300000, 0x41a20000, 0x41a20000, 0xc3aca000, 0x436fc000},
{0x3f800000, 0x3f800000, 0x41a40000, 0x40100000, 0x4383a000, 0xc3a32000},
{0xc0700000, 0xc0700000, 0x41b20000, 0x40b00000, 0xc2c18000, 0x41d00000},
{0x3e800000, 0x3f800000, 0x41cc0000, 0x41cc0000, 0x43af6000, 0x4342c000},
{0x40100000, 0x40000000, 0x41860000, 0x41e60000, 0x43420000, 0xc39d2000},
{0x40500000, 0x40400000, 0x40300000, 0x413c0000, 0x437f8000, 0xc39b2000},
{0x40200000, 0xc0980000, 0x41140000, 0x41140000, 0x43b18000, 0xc38e4000},
{0x40300000, 0x40980000, 0x41b80000, 0x418c0000, 0xc2c48000, 0xc3c24000},
{0x3f400000, 0xbe800000, 0x40d00000, 0x41bc0000, 0x43852000, 0xc340c000}};
void entry(void) {
    DWORD token = gp_start();
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (k = 0; k < 60; k++) {
        FRESH(); dump(0x100 + k, GdipAddPathArc(path, A[k][0], A[k][1], A[k][2], A[k][3], A[k][4], A[k][5]));
        FRESH(); dump(0x200 + k, GdipAddPathPie(path, A[k][0], A[k][1], A[k][2], A[k][3], A[k][4], A[k][5]));
    }
    FRESH(); dump(1, GdipAddPathArcI(path, 0, 0, 10, 10, A[0][4], A[0][5]));
    dump(2, GdipAddPathArcI(path, 0, 0, 10, 10, A[1][4], A[1][5]));
    dump(3, GdipAddPathPieI(path, 2, 2, 10, 8, A[2][4], A[2][5]));
    FRESH(); dump(4, GdipAddPathArcI(path, 0, 0, 0, 10, A[0][4], A[0][5]));
    dump(5, GdipAddPathArcI(path, 0, 0, 10, -1, A[0][4], A[0][5]));
    dump(6, GdipAddPathPieI(path, 0, 0, 0, 10, A[0][4], A[0][5]));
    dump(7, GdipAddPathPieI(path, 0, 0, 10, 10, A[0][4], A[8][5]));
    dump(8, GdipAddPathArcI(path, 0, 0, 10, 10, A[0][4], A[8][5]));
    say("n "); say_hex(GdipAddPathArc(0, 0, 0, 0, 0, 0, 0)); say(" "); say_hex(GdipAddPathPie(0, A[0][0], A[0][1], A[0][2], A[0][3], A[0][4], A[0][5])); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
