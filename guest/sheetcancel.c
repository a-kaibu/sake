/*
 * comctl32 の PropertySheetA の、ページが一つのシートを PSM_PRESSBUTTON の Cancel で閉じる流れと、その間のシートとボタンの
 * メッセージを問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#include "sheet.h"

void entry(void) {
    static const int four[] = {CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetcancel: start\r\n");
    run("single", 0, 1, 0, four);
    put("sheetcancel: end\r\n");
    put_held();
    ExitProcess(42);
}
