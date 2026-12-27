/*
 * comctl32 の PropertySheetA が、PSN_SETACTIVE の後でページを表示し、初期フォーカスを決めて (PSN_QUERYINITIALFOCUS・DM_SETDEFID)
 * モーダルの輪で最初のタイマを受けるまでを問うゲスト (中身は guest/sheet.h)。最初のタイマの中で終わる。
 */
#define STOP_AT_TICK
#include "sheet.h"

void entry(void) {
    static const int four[] = {OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetshow: start\r\n");
    run("single", 0, 1, 0, four);
    ExitProcess(1);
}
