/*
 * comctl32 の PropertySheetA が、ページを作る前にシートを作る所 (PSCB_PRECREATE のひな形と PSCB_INITIALIZED の時の窓) を問う
 * ゲスト (中身は guest/sheet.h)。PSCB_INITIALIZED の中で終わる。
 */
#define STOP_AT_INITIALIZED
#include "sheet.h"

void entry(void) {
    static const int none[] = {-1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetinit: start\r\n");
    run("single", 0, 1, 0, none);
    ExitProcess(1);
}
