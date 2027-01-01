/*
 * comctl32 の PropertySheetA の、PSP_USEREFPARENT と PSP_PREMATURE のページを問うゲスト (中身は guest/sheet.h)。参照の数は
 * シートの窓を並べるたびと、シートが閉じた後に書く。
 */
#define SHEET_VARIANTS
#define DUMP_REFERENCES
#include "sheet.h"

static void report(void) {
    put("  references ");
    number((LONG)counted);
    put("\r\n");
}

void entry(void) {
    static const int switched[] = {195, 101, 195, CANCEL, -1};
    static const int opened[] = {195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetref: start\r\n");
    page_flags = 0xC9;
    run("counted", 0, 2, 0, switched);
    report();
    page_flags = 0x89;
    second_flags = 0x489;
    run("premature", 0, 2, 0, switched);
    report();
    run("premature first", 0, 2, 1, opened);
    report();
    page_flags = 0x489;
    second_flags = 0;
    run("premature both", 0, 3, 0, opened);
    report();
    page_flags = 0x4C9;
    run("premature counted", 0, 2, 0, opened);
    report();
    put("sheetref: end\r\n");
    put_held();
    ExitProcess(42);
}
