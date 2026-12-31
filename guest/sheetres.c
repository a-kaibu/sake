/*
 * comctl32 の PropertySheetA の、資源のひな形のページと、旗の少ないページを問うゲスト (中身は guest/sheet.h、資源は
 * guest/sheetres.rc)。
 */
#define SHEET_VARIANTS
#define WATCH_ERROR
#include "sheet.h"

void entry(void) {
    static const int ok[] = {195, OK, -1};
    static const int switched[] = {101, 195, CANCEL, -1};
    static const int visited[] = {101, 102, 103, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetres: start\r\n");
    resources = TRUE;
    /* PSP_USECALLBACK だけ: 見出しはひな形の題名 */
    page_flags = 0x80;
    run("resource", 0, 2, 0, switched);
    page_flags = 0x88;
    run("resource titled", 0, 1, 0, ok);
    page_flags = 0;
    run("bare", 0, 2, 0, switched);
    /* 様式の違うひな形と DIALOGEX: ページに切り替えて、書き換えた様式を見る */
    page_flags = 0x80;
    resource_base = 200;
    run("styled", 0, 4, 0, visited);
    resources = FALSE;
    page_flags = 0x1;
    run("indirect bare", 0, 1, 0, ok);
    put("sheetres: end\r\n");
    put_held();
    ExitProcess(42);
}
