/*
 * comctl32 の PropertySheetA の、題名の形 (PSH_PROPTITLE)、右上の疑問符 (PSH_NOCONTEXTHELP)、ヘルプのボタン (PSH_HASHELP と
 * PSP_HASHELP) を問うゲスト (中身は guest/sheet.h)。
 */
#define SHEET_VARIANTS
#include "sheet.h"

void entry(void) {
    static const int ok[] = {195, OK, -1};
    static const int around[] = {101, 195, 100, 195, CANCEL, -1};
    static const int help[] = {209, 101, 195, 209, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheethelp: start\r\n");
    run("no context help", 0x02000000u, 1, 0, ok);
    run("property title", 0x1, 1, 0, ok);
    run("help without a page", 0x200, 1, 0, ok);
    page_flags = 0xA9;
    run("page help only", 0, 1, 0, ok);
    run("help", 0x200, 2, 0, help);
    page_flags = 0x89;
    second_flags = 0xA9;
    run("help on the second page", 0, 2, 0, around);
    run("help on the second page with a button", 0x200, 2, 0, around);
    page_flags = 0xA9;
    second_flags = 0x89;
    run("help on the first page", 0, 2, 0, around);
    put("sheethelp: end\r\n");
    put_held();
    ExitProcess(42);
}
