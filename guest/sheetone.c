/* comctl32 の PropertySheetA の、ページが一つのシートを OK で閉じる流れを問うゲスト (中身は guest/sheet.h)。 */
#define WATCH_CLOSE
#include "sheet.h"

void entry(void) {
    static const int four[] = {OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetone: start\r\n");
    run("single", 0, 1, 0, four);
    put("sheetone: end\r\n");
    put_held();
    ExitProcess(42);
}
