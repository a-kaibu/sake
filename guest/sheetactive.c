/*
 * comctl32 の PropertySheetA の、PSN_SETACTIVE に別のページを答えるシートと、PSN_QUERYINITIALFOCUS に行き先を答える
 * シートを問うゲスト (中身は guest/sheet.h、資源は guest/sheetactive.rc)。
 */
#define SHEET_VARIANTS
#include "sheet.h"

#define PSH_WIZARD 0x20u

void entry(void) {
    static const int across[] = {101, 195, CANCEL, -1};
    static const int back[] = {102, 195, 101, 195, CANCEL, -1};
    static const int shown[] = {195, CANCEL, -1};
    static const int walked[] = {182, 195, NEXT, 195, BACK, 195, CANCEL, -1};
    static const int ended[] = {182, 195, NEXT, 195, NEXT, 195, CANCEL, -1};
    static const int chosen[] = {195, 101, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetactive: start\r\n");
    skipper = 1;
    skip_with = -1;
    run("skip forward", 0, 3, 0, across);
    run("skip back", 0, 3, 0, back);
    run("skip start", 0, 3, 1, shown);
    skipper = 2;
    run("skip last", 0, 3, 0, back);
    skipper = 1;
    run("wizard skip", PSH_WIZARD, 3, 0, walked);
    skipper = 2;
    run("wizard skip last", PSH_WIZARD, 3, 0, ended);
    resources = TRUE;
    page_flags = 0x88;
    skipper = 1;
    skip_with = 102;
    run("named", 0, 3, 0, across);
    run("wizard named", PSH_WIZARD, 3, 0, walked);
    resources = FALSE;
    page_flags = 0x89;
    skipper = -1;
    chooser = 0;
    run("chosen focus", 0, 2, 0, chosen);
    put("sheetactive: end\r\n");
    put_held();
    ExitProcess(42);
}
