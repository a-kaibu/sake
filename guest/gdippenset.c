/*
 * GDI+ のペンの色・太さ・単位の読み書きと複製の格子。
 */
#define OUT_HELD 32768
#include "gdiplus.h"
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipClonePen(GPOBJ pen, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenColor(GPOBJ pen, DWORD color);
IMPORT DWORD WINAPI GdipGetPenColor(GPOBJ pen, DWORD *color);
IMPORT DWORD WINAPI GdipSetPenWidth(GPOBJ pen, REAL width);
IMPORT DWORD WINAPI GdipGetPenWidth(GPOBJ pen, REAL *width);
IMPORT DWORD WINAPI GdipSetPenUnit(GPOBJ pen, int unit);
IMPORT DWORD WINAPI GdipGetPenUnit(GPOBJ pen, int *unit);
IMPORT DWORD WINAPI GdipGetPenFillType(GPOBJ pen, int *type);
static void row3(const char *what, DWORD status, DWORD value) {
    say(what); say(" "); say_hex(status); say(" "); say_hex(value); end_line(); gp_flush();
}
static void look(const char *what, GPOBJ pen) {
    DWORD v = 0xccccccccu, st;
    st = GdipGetPenColor(pen, &v); row3(what, st, v);
    v = 0xccccccccu; st = GdipGetPenWidth(pen, &v); row3(what, st, v);
    v = 0xccccccccu; st = GdipGetPenUnit(pen, (int *)&v); row3(what, st, v);
    v = 0xccccccccu; st = GdipGetPenFillType(pen, (int *)&v); row3(what, st, v);
}
void entry(void) {
    static const DWORD WIDTHS[7] = {0x3f800000, 0, 0x80000000, 0xbf800000, 0x7fc00001, 0x7f800000, 0x41200000};
    DWORD token = gp_start();
    GPOBJ pen = 0, copy = (GPOBJ)UNSET;
    DWORD v;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreatePen1(0x80102030, 0x40400000, 0, &pen);
    look("made", pen);
    for (i = 0; i < 7; i++) {
        row3("width", GdipSetPenWidth(pen, WIDTHS[i]), WIDTHS[i]);
        look("w", pen);
    }
    for (i = -1; i < 9; i++) {
        row3("unit", GdipSetPenUnit(pen, i), (DWORD)i);
        look("u", pen);
    }
    row3("color", GdipSetPenColor(pen, 0x11223344), 0);
    look("c", pen);
    row3("clone", GdipClonePen(pen, &copy), copy == (GPOBJ)UNSET);
    row3("recolor", GdipSetPenColor(pen, 0xff000000), 0);
    look("orig", pen);
    look("copy", copy);
    row3("delete", GdipDeletePen(copy), 0);
    copy = (GPOBJ)UNSET;
    row3("cnull", GdipClonePen(0, &copy), copy == (GPOBJ)UNSET);
    row3("cnullout", GdipClonePen(pen, 0), 0);
    row3("sc", GdipSetPenColor(0, 1), 0);
    row3("sw", GdipSetPenWidth(0, 0x3f800000), 0);
    row3("su", GdipSetPenUnit(0, 2), 0);
    v = 0xccccccccu; row3("gc", GdipGetPenColor(0, &v), v);
    row3("gcn", GdipGetPenColor(pen, 0), 0);
    v = 0xccccccccu; row3("gw", GdipGetPenWidth(0, &v), v);
    row3("gwn", GdipGetPenWidth(pen, 0), 0);
    v = 0xccccccccu; row3("gu", GdipGetPenUnit(0, (int *)&v), v);
    row3("gun", GdipGetPenUnit(pen, 0), 0);
    v = 0xccccccccu; row3("gf", GdipGetPenFillType(0, (int *)&v), v);
    row3("gfn", GdipGetPenFillType(pen, 0), 0);
    GdipDeletePen(pen);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
