/*
 * comctl32 の PropertySheetA が、始めのページを作って PSN_SETACTIVE を送るまで (PSPCB_CREATE、ページのダイアログ、シートの大きさと
 * 子の位置) を問うゲスト (中身は guest/sheet.h)。PSN_SETACTIVE の中で終わる。
 */
#define STOP_AT_SETACTIVE
#include "sheet.h"

void entry(void) {
    static const int none[] = {-1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetpage: start\r\n");
    run("single", 0, 1, 0, none);
    ExitProcess(1);
}
