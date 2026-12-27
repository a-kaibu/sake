/*
 * comctl32 の PropertySheetA の、ページが二つのシートで PSM_SETCURSEL でページを切り替えて戻し、OK で閉じる間のシートとボタンの
 * メッセージを問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#include "sheet.h"

void entry(void) {
    static const int two[] = {101, 100, OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheettabs: start\r\n");
    run("two", 0, 2, 0, two);
    put("sheettabs: end\r\n");
    put_held();
    ExitProcess(42);
}
