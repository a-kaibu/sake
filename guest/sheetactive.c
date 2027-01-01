/*
 * comctl32 の PropertySheetA の、PSN_SETACTIVE に別のページを答えるシートと、PSN_QUERYINITIALFOCUS に行き先を答える
 * シートを問うゲスト (中身は guest/sheet.h、資源は guest/sheetactive.rc)。
 */
#define SHEET_VARIANTS
#define DUMP_SELECTION
#define HIDE_RESOURCE_ERROR
#include "sheet.h"

#define PSH_WIZARD 0x20u

/* 押しボタンが二つの、sheet.h の body と同じ大きさのページ */
_Alignas(4) static WORD pair[] = {
    0x0044, 0x4800, 0, 0, 2, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
    0x0000, 0x5001, 0, 0, 10, 40, 50, 14, 301, 0xffff, 0x80, 'N', 'o', 0, 0, 0,
};

void entry(void) {
    static const int across[] = {101, 195, CANCEL, -1};
    static const int back[] = {102, 195, 101, 195, CANCEL, -1};
    static const int shown[] = {195, CANCEL, -1};
    static const int walked[] = {182, 195, NEXT, 195, BACK, 195, CANCEL, -1};
    static const int ended[] = {182, 195, NEXT, 195, NEXT, 195, CANCEL, -1};
    static const int jumped[] = {182, 195, NEXT, 195, CANCEL, -1};
    static const int returned[] = {182, NEXT, 183, NEXT, 183, BACK, 195, CANCEL, -1};
    static const int applied[] = {197, 193, APPLY, 195, CANCEL, -1};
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
    run("skip start last", 0, 3, 2, shown);
    skipper = 1;
    skip_with = 999;
    run("unknown name", 0, 3, 0, across);
    skip_with = -1;
    run("wizard skip", PSH_WIZARD, 3, 0, walked);
    skipper = 2;
    run("wizard skip last", PSH_WIZARD, 3, 0, ended);
    skipper = -1;
    run("apply skip", 0, 3, 0, applied);
    resources = TRUE;
    page_flags = 0x88;
    skipper = 1;
    skip_with = 102;
    run("named", 0, 3, 0, across);
    run("wizard named", PSH_WIZARD, 3, 0, walked);
    skipper = -1;
    refused_code = -207;
    refused_with = 102;
    run("jump next", PSH_WIZARD, 3, 0, jumped);
    refused_with = 999;
    run("jump nowhere", PSH_WIZARD, 3, 0, jumped);
    refused_code = -206;
    refused_with = 102;
    run("jump back", PSH_WIZARD, 3, 0, returned);
    refused_code = 0;
    resources = FALSE;
    page_flags = 0x89;
    skipper = -1;
    chooser = 0;
    run("outside focus", 0, 2, 0, chosen);
    other = pair;
    chooser = 1;
    chosen_id = 301;
    run("chosen focus", 0, 2, 0, chosen);
    run("chosen start", 0, 2, 1, shown);
    run("wizard chosen", PSH_WIZARD, 2, 1, shown);
    other = NULL;
    put("sheetactive: end\r\n");
    put_held();
    ExitProcess(42);
}
