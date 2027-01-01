/* comctl32 の PropertySheetW の、W 版のシートへのメッセージ (題名と完了の文字) を問うゲスト (中身は guest/sheet.h)。 */
#define SHEET_WIDE
#define SHEET_EXTRA
#include "sheet.h"

#define PSH_WIZARD 0x20u
#define PSH_PROPTITLE 0x1u

static void extra(int code) {
    switch (code) {
    case 0: /* PSM_SETTITLEW */
        ask(PSM(120), 0, (LPARAM)L"Wide title");
        break;
    case 1: /* PSM_SETTITLEW の PSH_PROPTITLE */
        ask(PSM(120), PSH_PROPTITLE, (LPARAM)L"Wide named");
        break;
    case 2: /* PSM_SETFINISHTEXTW */
        ask(PSM(121), 0, (LPARAM)L"Wide done");
        break;
    }
}

void entry(void) {
    static const int title[] = {300, 195, 301, 195, CANCEL, -1};
    static const int finish[] = {182, 195, 302, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetmsgw: start\r\n");
    run("titled", 0, 1, 0, title);
    run("finish text", PSH_WIZARD, 2, 0, finish);
    put("sheetmsgw: end\r\n");
    put_held();
    ExitProcess(42);
}
