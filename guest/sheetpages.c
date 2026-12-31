/*
 * comctl32 の PropertySheetA の、二つのページを作ったシートの適用、0 でない始めのページ、大きさの違うページの混じるシートを
 * 問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#define WATCH_APPLY
#define WATCH_SELECTION
#include "sheet.h"

/* sheet.h の body より広くて低い、240 x 90 のページ */
_Alignas(4) static WORD wide[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 240, 90, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

void entry(void) {
    static const int applied[] = {101, 197, APPLY, 195, CANCEL, -1};
    static const int started[] = {195, 100, OK, -1};
    static const int sized[] = {101, 195, OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetpages: start\r\n");
    run("applied", 0, 2, 0, applied);
    run("started", 0, 2, 1, started);
    other = wide;
    run("wider second", 0, 2, 0, sized);
    run("wider start", 0, 2, 1, started);
    put("sheetpages: end\r\n");
    put_held();
    ExitProcess(42);
}
