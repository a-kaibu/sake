/*
 * comctl32 の PropertySheetA の、呼び返しの無いシート、PSH_NOAPPLYNOW、PSH_PROPSHEETPAGE のページの配列を問うゲスト (中身は guest/sheet.h)。
 */
#define SHEET_VARIANTS
#include "sheet.h"

void entry(void) {
    static const int ok[] = {195, OK, -1};
    static const int switched[] = {101, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetforms: start\r\n");
    run("no apply", 0x80, 1, 0, ok);
    as_array = TRUE;
    run("array", 0, 2, 0, switched);
    as_array = FALSE;
    without_callback = TRUE;
    run("no callback", 0, 2, 0, switched);
    put("sheetforms: end\r\n");
    put_held();
    ExitProcess(42);
}
