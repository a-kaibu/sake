/*
 * comctl32 の PropertySheetA の、開いた後のページの追加 (PSM_ADDPAGE・PSM_INSERTPAGE) と削除 (PSM_REMOVEPAGE) を問う
 * ゲスト (中身は guest/sheet.h)。
 */
#define SHEET_VARIANTS
#define SHEET_EXTRA
#include "sheet.h"

#define PSM_ADDPAGE_ PSM(103)
#define PSM_REMOVEPAGE_ PSM(102)
#define PSM_INSERTPAGE_ PSM(119)

/* 番号 3 と 4 のページ (開いた後に足す) のハンドル */
static void *extra_handles[5];

static void make(int i) {
    static const LPCSTR titles[] = {"zero", "one", "two", "three", "four"};
    static PAGE later[5];
    later[i] = (PAGE){sizeof(PAGE), 0x89, GetModuleHandleA(NULL), body, 0, titles[i], (void *)page_proc, (DWORD)i, (void *)page_call, NULL, NULL, NULL};
    extra_handles[i] = CreatePropertySheetPageA(&later[i]);
    count = i + 1;
}

/* タブの数と今の番号 */
static void tabs(void) {
    HWND tab = GetDlgItem(sheet, 12320);
    put("  tabs ");
    number((LONG)SendMessageA(tab, 0x1304, 0, 0));
    put(" selected ");
    number((LONG)SendMessageA(tab, 0x130b, 0, 0));
    put("\r\n");
}

static void extra(int code) {
    switch (code) {
    case 0: /* 末尾へ足す */
        make(2);
        ask(PSM_ADDPAGE_, 0, (LPARAM)extra_handles[2]);
        break;
    case 1: /* 始めへ挿す */
        make(3);
        ask(PSM_INSERTPAGE_, 0, (LPARAM)extra_handles[3]);
        break;
    case 2: /* 番号 1 を消す */
        ask(PSM_REMOVEPAGE_, 1, 0);
        break;
    case 3: /* 番号 0 を消す */
        ask(PSM_REMOVEPAGE_, 0, 0);
        break;
    case 4: /* 始めのページの二つ目をハンドルで消す */
        ask(PSM_REMOVEPAGE_, 0, (LPARAM)handles[1]);
        break;
    case 5: /* 無い番号を消す */
        ask(PSM_REMOVEPAGE_, 7, 0);
        break;
    case 6:
        tabs();
        break;
    case 7: /* 番号 1 のページの後ろへ挿す (ハンドルで) */
        make(4);
        ask(PSM_INSERTPAGE_, (WPARAM)handles[1], (LPARAM)extra_handles[4]);
        break;
    case 8:
        ask(CURRENTPAGE, 0, 0);
        break;
    }
}

void entry(void) {
    static const int added[] = {300, 306, 195, 102, 195, OK, -1};
    static const int unvisited[] = {300, 306, CANCEL, -1};
    static const int inserted[] = {301, 306, 195, 100, 195, CANCEL, -1};
    static const int before[] = {307, 306, 195, CANCEL, -1};
    static const int removed[] = {302, 306, 195, OK, -1};
    static const int current[] = {303, 306, 195, CANCEL, -1};
    static const int by_handle[] = {101, 100, 304, 306, 195, OK, -1};
    static const int visited[] = {101, 302, 306, 195, CANCEL, -1};
    static const int missing[] = {305, 306, CANCEL, -1};
    static const int first_ok[] = {303, 308, 195, OK, -1};
    static const int first_cancel[] = {303, 101, 308, 195, CANCEL, -1};
    static const int first_of_two[] = {303, 308, 306, CANCEL, -1};
    static const int earlier[] = {101, 303, 308, 306, 195, OK, -1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetpagelist: start\r\n");
    run("added", 0, 2, 0, added);
    run("added unvisited", 0, 2, 0, unvisited);
    run("inserted", 0, 2, 0, inserted);
    run("inserted before", 0, 2, 0, before);
    run("removed", 0, 3, 0, removed);
    run("removed current", 0, 3, 0, current);
    run("removed by handle", 0, 3, 0, by_handle);
    run("removed visited current", 0, 3, 0, visited);
    run("removed missing", 0, 2, 0, missing);
    run("removed first then ok", 0, 3, 0, first_ok);
    run("removed first then switched", 0, 3, 0, first_cancel);
    run("removed first of two", 0, 2, 0, first_of_two);
    run("removed earlier", 0, 3, 0, earlier);
    put("sheetpagelist: end\r\n");
    put_held();
    ExitProcess(42);
}
