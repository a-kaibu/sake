#define OUT_HELD 65536
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipClonePen(GPOBJ pen, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipSetPenStartCap(GPOBJ pen, int cap);
IMPORT DWORD WINAPI GdipSetPenEndCap(GPOBJ pen, int cap);
IMPORT DWORD WINAPI GdipSetPenDashCap197819(GPOBJ pen, int cap);
IMPORT DWORD WINAPI GdipSetPenLineCap197819(GPOBJ pen, int start, int end, int dash);
IMPORT DWORD WINAPI GdipSetPenLineJoin(GPOBJ pen, int join);
IMPORT DWORD WINAPI GdipSetPenMiterLimit(GPOBJ pen, DWORD limit);
IMPORT DWORD WINAPI GdipGetPenStartCap(GPOBJ pen, int *cap);
IMPORT DWORD WINAPI GdipGetPenEndCap(GPOBJ pen, int *cap);
IMPORT DWORD WINAPI GdipGetPenDashCap197819(GPOBJ pen, int *cap);
IMPORT DWORD WINAPI GdipGetPenLineJoin(GPOBJ pen, int *join);
IMPORT DWORD WINAPI GdipGetPenMiterLimit(GPOBJ pen, DWORD *limit);
static void state(GPOBJ pen) {
    int a = -7, b = -7, c = -7, d = -7;
    DWORD m = 0x77;
    say(" "); say_hex(GdipGetPenStartCap(pen, &a)); say(" "); say_hex(GdipGetPenEndCap(pen, &b));
    say(" "); say_hex(GdipGetPenDashCap197819(pen, &c)); say(" "); say_hex(GdipGetPenLineJoin(pen, &d)); say(" "); say_hex(GdipGetPenMiterLimit(pen, &m));
    say(" "); say_hex(a); say(" "); say_hex(b); say(" "); say_hex(c); say(" "); say_hex(d); say(" "); say_hex(m);
    end_line();
}
void entry(void) {
    DWORD token = gp_start();
    static const int V[14] = {-1, 0, 1, 2, 3, 4, 5, 0x10, 0x11, 0x12, 0x14, 0x15, 0xff, 0x100};
    static const DWORD M[10] = {0xbf800000, 0, 0x3f000000, 0x3f800000, 0x40000000, 0x41200000, 0x7f800000, 0x7fc00000, 0x80000000, 0x3f7fffff};
    GPOBJ pen = 0, copy = 0;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreatePen1(0xff336699, 0x40400000, 2, &pen);
    say("d"); state(pen);
    for (i = 0; i < 14; i++) { say("s "); say_hex(V[i]); say(" "); say_hex(GdipSetPenStartCap(pen, V[i])); state(pen); }
    for (i = 0; i < 14; i++) { say("e "); say_hex(V[i]); say(" "); say_hex(GdipSetPenEndCap(pen, V[i])); state(pen); }
    for (i = 0; i < 14; i++) { say("h "); say_hex(V[i]); say(" "); say_hex(GdipSetPenDashCap197819(pen, V[i])); state(pen); }
    for (i = 0; i < 14; i++) { say("j "); say_hex(V[i]); say(" "); say_hex(GdipSetPenLineJoin(pen, V[i])); state(pen); }
    for (i = 0; i < 14; i++) { say("l "); say_hex(V[i]); say(" "); say_hex(GdipSetPenLineCap197819(pen, V[i], V[(i + 3) % 14], V[(i + 5) % 14])); state(pen); }
    for (i = 0; i < 10; i++) { say("m "); say_hex(M[i]); say(" "); say_hex(GdipSetPenMiterLimit(pen, M[i])); state(pen); }
    GdipClonePen(pen, &copy);
    say("k"); state(copy);
    say("n "); say_hex(GdipSetPenStartCap(0, 0)); say(" "); say_hex(GdipGetPenStartCap(pen, 0)); say(" "); say_hex(GdipGetPenMiterLimit(pen, 0)); say(" "); say_hex(GdipSetPenLineJoin(0, 0)); say(" "); say_hex(GdipGetPenLineJoin(0, 0)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
