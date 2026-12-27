/*
 * comctl32 の PropertySheetA の、ページが一つのシートを OK と Cancel の WM_COMMAND で閉じる間のシートとボタンのメッセージを問う
 * ゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#include "sheet.h"

void entry(void) {
    static const int s0[] = {201, -1};
    static const int s1[] = {202, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetcommand: start\r\n");
    run("ok", 0, 1, 0, s0);
    run("cancel", 0, 1, 0, s1);
    put("sheetcommand: end\r\n");
    put_held();
    ExitProcess(42);
}
