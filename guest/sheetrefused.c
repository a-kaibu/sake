/*
 * comctl32 の PropertySheetA の、作れないページを問うゲスト (中身は guest/sheet.h): PSPCB_CREATE が 0 を返すページを、
 * 始めのページと後から選ぶページにする。選び直しの無い番号の PSM_SETCURSEL も送る。
 */
#define SHEET_VARIANTS
#define DUMP_SELECTION
#include "sheet.h"

void entry(void) {
    static const int switched[] = {195, 101, 195, CANCEL, -1};
    static const int opened[] = {195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetrefused: start\r\n");
    refusing = 1;
    run("later refused", 0, 3, 0, switched);
    refusing = 0;
    run("start refused", 0, 3, 0, opened);
    run("before start refused", 0, 3, 1, opened);
    refusing = 2;
    run("last refused", 0, 3, 0, opened);
    refusing = 2;
    run("start last refused", 0, 3, 2, opened);
    refusing = 1;
    {
        static const int back[] = {101, 195, 101, 195, CANCEL, -1};
        static const int forward[] = {101, 195, 102, 195, CANCEL, -1};
        run("from last refused", 0, 3, 2, back);
        run("forward refused", 0, 3, 0, forward);
        refusing = 3;
        run("later of four", 0, 4, 2, forward);
    }
    refusing = -2;
    run("all refused", 0, 3, 0, opened);
    refusing = -1;
    put("sheetrefused: end\r\n");
    put_held();
    ExitProcess(42);
}
