/*
 * comctl32 の PropertySheetA の、シートへのメッセージ (変更の取り消し、閉じる表示、題名、完了の文字、適用、タブ、兄弟への問い、
 * 再起動の指定、番号のページへの切り替え) を問うゲスト (中身は guest/sheet.h、資源は guest/sheetmsg.rc)。
 */
#define SHEET_VARIANTS
#define SHEET_EXTRA
#define HIDE_RESOURCE_ERROR
#include "sheet.h"

#define PSH_WIZARD 0x20u
#define PSH_PROPTITLE 0x1u

static void extra(int code) {
    switch (code) {
    case 0: /* PSM_UNCHANGED: 今のページ */
        ask(PSM(109), (WPARAM)ask(CURRENTPAGE, 0, 0), 0);
        break;
    case 1: /* PSM_UNCHANGED: 始めのページ */
        ask(PSM(109), (WPARAM)pages[0], 0);
        break;
    case 2: /* PSM_CANCELTOCLOSE */
        ask(PSM(107), 0, 0);
        break;
    case 3: /* PSM_SETTITLE */
        ask(PSM(111), 0, (LPARAM) "New title");
        break;
    case 4: /* PSM_SETTITLE の PSH_PROPTITLE */
        ask(PSM(111), PSH_PROPTITLE, (LPARAM) "Named");
        break;
    case 5: /* PSM_SETFINISHTEXT */
        ask(PSM(115), 0, (LPARAM) "All done");
        break;
    case 6: /* PSM_APPLY */
        ask(PSM(110), 0, 0);
        break;
    case 7: /* PSM_GETTABCONTROL */
        ask(GETTAB, 0, 0);
        break;
    case 8: /* PSM_QUERYSIBLINGS */
        sibling_answer = 0;
        ask(QUERYSIBLINGS, 5, 6);
        break;
    case 9: /* PSM_QUERYSIBLINGS: 番号 1 のページが答える */
        sibling = 1;
        sibling_answer = 33;
        ask(QUERYSIBLINGS, 5, 6);
        break;
    case 10: /* PSM_RESTARTWINDOWS */
        ask(PSM(105), 0, 0);
        break;
    case 11: /* PSM_REBOOTSYSTEM */
        ask(PSM(106), 0, 0);
        break;
    case 12: /* PSM_SETCURSELID */
        ask(PSM(114), 0, 101);
        break;
    case 13: /* PSM_SETCURSELID: 無い番号 */
        ask(PSM(114), 0, 999);
        break;
    case 14: /* PSM_SETTITLEW */
        ask(PSM(120), 0, (LPARAM)L"Wide title");
        break;
    case 15: /* PSM_SETFINISHTEXTW */
        ask(PSM(121), 0, (LPARAM)L"Wide done");
        break;
    }
}

void entry(void) {
    static const int unchanged[] = {197, 300, 195, CANCEL, -1};
    static const int kept[] = {101, 197, 100, 197, 300, 195, 101, 195, 301, 195, CANCEL, -1};
    static const int closing[] = {302, 195, CANCEL, -1};
    static const int closed[] = {197, 302, 195, OK, -1};
    static const int titled[] = {303, 195, 304, 195, CANCEL, -1};
    static const int finished[] = {182, 195, 305, 195, CANCEL, -1};
    static const int applied[] = {197, 306, 195, CANCEL, -1};
    static const int tabbed[] = {307, CANCEL, -1};
    static const int asked[] = {101, 102, 308, 309, CANCEL, -1};
    static const int restarted[] = {197, 310, OK, -1};
    static const int rebooted[] = {197, 311, OK, -1};
    static const int cancelled[] = {310, CANCEL, -1};
    static const int numbered[] = {312, 195, 313, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetmsg: start\r\n");
    run("unchanged", 0, 2, 0, unchanged);
    run("kept changed", 0, 2, 0, kept);
    run("cancel to close", 0, 1, 0, closing);
    run("closed", 0, 1, 0, closed);
    run("titled", 0, 1, 0, titled);
    run("finish text", PSH_WIZARD, 2, 0, finished);
    run("apply", 0, 1, 0, applied);
    run("tab", 0, 1, 0, tabbed);
    run("siblings", 0, 3, 0, asked);
    run("restart", 0, 1, 0, restarted);
    run("reboot", 0, 1, 0, rebooted);
    run("restart cancelled", 0, 1, 0, cancelled);
    {
        static const int both[] = {197, 311, 310, OK, -1};
        static const int reversed[] = {197, 310, 311, OK, -1};
        static const int unvisited[] = {308, 309, CANCEL, -1};
        static const int untouched[] = {306, 195, CANCEL, -1};
        static const int unchanged_restart[] = {310, OK, -1};
        static const int wide_title[] = {314, 195, CANCEL, -1};
        static const int wide_finish[] = {182, 195, 315, 195, CANCEL, -1};
        static const int finish_first[] = {182, 195, NEXT, 305, 195, CANCEL, -1};
        static const int finish_back[] = {182, 195, NEXT, 183, 195, 305, 195, CANCEL, -1};
        run("reboot then restart", 0, 1, 0, both);
        run("restart then reboot", 0, 1, 0, reversed);
        run("restart unchanged", 0, 1, 0, unchanged_restart);
        run("apply untouched", 0, 1, 0, untouched);
        run("unvisited siblings", 0, 3, 0, unvisited);
        run("wide title", 0, 1, 0, wide_title);
        run("wide finish", PSH_WIZARD, 2, 0, wide_finish);
        run("finish after next", PSH_WIZARD, 3, 0, finish_first);
        run("finish with back", PSH_WIZARD, 3, 0, finish_back);
    }
    resources = TRUE;
    page_flags = 0x88;
    run("numbered", 0, 3, 0, numbered);
    put("sheetmsg: end\r\n");
    put_held();
    ExitProcess(42);
}
