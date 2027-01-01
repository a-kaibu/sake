/*
 * comctl32 の PropertySheetA の、ウィザード形式 (PSH_WIZARD) のシートを問うゲスト (中身は guest/sheet.h)。PSM_SETWIZBUTTONS、
 * PSM_PRESSBUTTON と、戻る・次へ・完了のボタンの WM_COMMAND を問う。
 */
#define SHEET_VARIANTS
#include "sheet.h"

#define PSH_WIZARD 0x20u
#define ID_BACK 12323
#define ID_NEXT 12324
#define ID_FINISH 12325

/* sheet.h の body より広くて低い、240 x 90 のページ */
_Alignas(4) static WORD wide[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 240, 90, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

/* シートのタブより大きい、300 x 150 のページ */
_Alignas(4) static WORD big[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 300, 150, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

void entry(void) {
    static const int walked[] = {182, 195, NEXT, 183, 195, NEXT, 185, 195, BACK, 183, 189, 195, NEXT, 185, FINISH, -1};
    static const int clicked[] = {182, 200 + ID_NEXT, 183, 195, 200 + ID_BACK, 182, 200 + ID_NEXT, 183, 200 + ID_NEXT, 185, 195, 200 + ID_FINISH, -1};
    static const int cancelled[] = {182, 195, CANCEL, -1};
    static const int across[] = {182, 195, NEXT, 183, 195, CANCEL, -1};
    static const int disabled[] = {192, 195, 180, 195, 181, 195, CANCEL, -1};
    static const int help[] = {182, 195, 200 + 9, CANCEL, -1};
    static const int enabled[] = {189, 195, 183, 195, 187, 195, 189, 195, 191, 195, CANCEL, -1};
    static const int stayed[] = {182, 195, NEXT, 195, CANCEL, -1};
    static const int kept[] = {182, NEXT, 183, BACK, 195, CANCEL, -1};
    static const int unfinished[] = {185, 195, FINISH, 195, CANCEL, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetwizard: start\r\n");
    run("walk", PSH_WIZARD, 3, 0, walked);
    run("click", PSH_WIZARD, 3, 0, clicked);
    run("cancel", PSH_WIZARD, 2, 0, cancelled);
    run("disabled finish", PSH_WIZARD, 1, 0, disabled);
    other = wide;
    run("wider second", PSH_WIZARD, 2, 0, across);
    other = NULL;
    page_flags = 0xA9;
    run("help", PSH_WIZARD | 0x200u, 1, 0, help);
    second_flags = 0;
    page_flags = 0x89;
    run("enable", PSH_WIZARD, 1, 0, enabled);
    other = big;
    run("bigger second", PSH_WIZARD, 2, 0, across);
    other = NULL;
    refused_code = -207;
    refused_with = -1;
    run("next refused", PSH_WIZARD, 2, 0, stayed);
    refused_code = -206;
    run("back refused", PSH_WIZARD, 2, 0, kept);
    refused_code = -208;
    refused_with = 1;
    run("finish refused", PSH_WIZARD, 1, 0, unfinished);
    put("sheetwizard: end\r\n");
    put_held();
    ExitProcess(42);
}
