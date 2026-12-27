/* comctl32 の PropertySheetW の、ページが二つのシートを切り替えて OK で閉じる流れを問うゲスト (中身は guest/sheet.h)。 */
#define WATCH_CLOSE
#define SHEET_WIDE
#include "sheet.h"

void entry(void) {
    static const int two[] = {101, 100, OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetwide: start\r\n");
    run("two", 0, 2, 0, two);
    put("sheetwide: end\r\n");
    put_held();
    ExitProcess(42);
}
