/* GDI+ のペンの点線の形・長さの並び・始めの位置の設定と読み出し。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, DWORD width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipClonePen(GPOBJ pen, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenDashStyle(GPOBJ pen, int style);
IMPORT DWORD WINAPI GdipGetPenDashStyle(GPOBJ pen, int *style);
IMPORT DWORD WINAPI GdipSetPenDashArray(GPOBJ pen, const DWORD *dash, int count);
IMPORT DWORD WINAPI GdipGetPenDashArray(GPOBJ pen, DWORD *dash, int count);
IMPORT DWORD WINAPI GdipGetPenDashCount(GPOBJ pen, int *count);
IMPORT DWORD WINAPI GdipSetPenDashOffset(GPOBJ pen, DWORD offset);
IMPORT DWORD WINAPI GdipGetPenDashOffset(GPOBJ pen, DWORD *offset);

static void state(GPOBJ pen) {
    int style = 99, count = 99, i;
    DWORD values[8], offset = 0x12345678;
    for (i = 0; i < 8; i++) values[i] = 0xcccccccc;
    say(" s"); say_status(GdipGetPenDashStyle(pen, &style)); say(" "); say_dec((DWORD)style);
    say(" n"); say_status(GdipGetPenDashCount(pen, &count)); say(" "); say_dec((DWORD)count);
    say(" a"); say_status(GdipGetPenDashArray(pen, values, count > 0 && count <= 8 ? count : 8));
    say_words(values, 8);
    say(" o"); say_status(GdipGetPenDashOffset(pen, &offset)); say(" "); say_hex(offset);
    end_line();
}

void entry(void) {
    DWORD token = gp_start();
    static const DWORD custom[5] = {0x40000000, 0x3f800000, 0x3f000000, 0x40400000, 0x3fc00000};
    static const DWORD three[3] = {0x40000000, 0x3f800000, 0x40400000};
    static const DWORD bad[3] = {0x40000000, 0, 0xbf800000};
    static const DWORD huge[2] = {0x7f7fffff, 0x3f800000};
    static const DWORD tiny[2] = {0x3dcccccd, 0x3dcccccd};
    static const DWORD nan[2] = {0x7fc00000, 0x3f800000};
    static const DWORD inf[2] = {0x7f800000, 0x3f800000};
    GPOBJ pen = 0, copy = 0;
    DWORD values[8];
    int style, count, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreatePen1(0xffffffff, 0x40000000, 2, &pen);
    say("new"); state(pen);
    say("custom_from_solid "); say_status(GdipSetPenDashStyle(pen, 5)); state(pen);
    for (style = -1; style < 7; style++) {
        say("style "); say_dec((DWORD)style); say(" "); SetLastError(MARK); say_status(GdipSetPenDashStyle(pen, style)); state(pen);
    }
    say("arr4 "); say_status(GdipSetPenDashArray(pen, custom, 4)); state(pen);
    say("arr1 "); say_status(GdipSetPenDashArray(pen, custom, 1)); state(pen);
    say("arr5 "); say_status(GdipSetPenDashArray(pen, custom, 5)); state(pen);
    say("arr0 "); say_status(GdipSetPenDashArray(pen, custom, 0)); state(pen);
    say("neg "); say_status(GdipSetPenDashArray(pen, three, -1)); state(pen);
    say("arrbad "); say_status(GdipSetPenDashArray(pen, bad, 2)); state(pen);
    say("arrneg "); say_status(GdipSetPenDashArray(pen, bad, 3)); state(pen);
    say("set3 "); say_status(GdipSetPenDashArray(pen, three, 3)); state(pen);
    for (i = 0; i < 6; i++) {
        say("get "); say_dec((DWORD)i); say(" "); say_status(GdipGetPenDashArray(pen, values, i)); end_line();
    }
    say("getnull "); say_status(GdipGetPenDashArray(pen, NULL, 3)); say_status(GdipGetPenDashStyle(pen, NULL)); say_status(GdipGetPenDashCount(pen, NULL)); say_status(GdipGetPenDashOffset(pen, NULL)); end_line();
    say("nullpen "); say_status(GdipGetPenDashStyle(NULL, &count)); say_status(GdipSetPenDashStyle(NULL, 1)); say_status(GdipSetPenDashArray(NULL, three, 3)); say_status(GdipSetPenDashArray(pen, NULL, 3)); say_status(GdipSetPenDashOffset(NULL, 0)); end_line();
    say("huge "); say_status(GdipSetPenDashArray(pen, huge, 2)); state(pen);
    say("tiny "); say_status(GdipSetPenDashArray(pen, tiny, 2)); state(pen);
    say("nan "); say_status(GdipSetPenDashArray(pen, nan, 2)); state(pen);
    say("inf "); say_status(GdipSetPenDashArray(pen, inf, 2)); state(pen);
    say("offnan "); say_status(GdipSetPenDashOffset(pen, 0x7fc00000)); state(pen);
    say("off "); say_status(GdipSetPenDashOffset(pen, 0xc0200000)); state(pen);
    GdipSetPenDashStyle(pen, 3);
    GdipSetPenDashOffset(pen, 0x3fc00000);
    say("clone "); say_status(GdipClonePen(pen, &copy)); state(copy);
    say("solid_then_custom "); GdipSetPenDashStyle(copy, 0); say_status(GdipSetPenDashStyle(copy, 5)); state(copy);
    GdipDeletePen(copy);
    GdipDeletePen(pen);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
