/*
 * comctl32 の PropertySheetA の、ページが二つのシートで PSM_SETCURSEL でページを切り替えて戻してから閉じる、切り替えた先で Cancel
 * する、切り替えずに OK する間のシートとボタンのメッセージを問うゲスト (中身は guest/sheet.h)。
 */
#define WATCH_CLOSE
#define WATCH_ERASE
#include "sheet.h"

/* sheet.h の body と同じで、押しボタンの番号だけが 301 */
_Alignas(4) static WORD numbered[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 301, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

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
    other = numbered;
    run("numbered", 0, 2, 0, two);
    put("sheettabs: end\r\n");
    put_held();
    ExitProcess(42);
}
