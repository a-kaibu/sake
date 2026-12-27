/*
 * comctl32 の PropertySheetA の、ページが二つのシートで PSM_SETCURSEL でページを切り替えて戻してから閉じる、切り替えた先で Cancel
 * する、切り替えずに OK する間のシートとボタンのメッセージを問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#include "sheet.h"

void entry(void) {
    static const int two[] = {101, 100, OK, -1};
    static const int cancelled[] = {101, CANCEL, -1};
    static const int unvisited[] = {OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheettabs: start\r\n");
    run("two", 0, 2, 0, two);
    run("cancelled", 0, 2, 0, cancelled);
    run("unvisited", 0, 2, 0, unvisited);
    put("sheettabs: end\r\n");
    put_held();
    ExitProcess(42);
}
