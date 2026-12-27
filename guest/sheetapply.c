/*
 * comctl32 の PropertySheetA の、ページが一つのシートで PSM_CHANGED の後に PSM_PRESSBUTTON の適用を押し、Cancel で閉じる間の
 * シートとボタンのメッセージを問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#define WATCH_APPLY
#include "sheet.h"

void entry(void) {
    static const int s0[] = {197, 195, APPLY, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetapply: start\r\n");
    run("changed", 0, 1, 0, s0);
    put("sheetapply: end\r\n");
    put_held();
    ExitProcess(42);
}
