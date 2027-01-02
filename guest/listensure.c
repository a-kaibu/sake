/*
 * 画面に出した SysListView32 の、動かさなくて済む LVM_ENSUREVISIBLE が何を描き直すかを問うゲスト
 * (7-Zip File Manager のフォルダーを開いた後の順)。場面の作り方は `listshow.h`。
 */
#include "listshow.h"

IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

static void waiting(const char *label, HWND list) {
    RECT rect = {0, 0, 0, 0};
    put(label);
    number(" update=", GetUpdateRect(list, &rect, 0));
    number(" left=", (int)rect.left);
    number(" top=", (int)rect.top);
    number(" right=", (int)rect.right);
    number(" bottom=", (int)rect.bottom);
    put("\r\n");
}

static void ensured(HWND list, int item, int partial) {
    number(" ensure=", item);
    number(" partial=", partial);
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 19u, (WPARAM)item, partial));
    waiting(" after", list);
}

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    int flags = FOCUSED | CARET;
    HWND list = opened("ensure shown", parent, 0x46010241u, images, font, flags);
    waiting("shown", list);
    ensured(list, -1, 0);
    ensured(list, 3, 0);
    ensured(list, 0, 0);
    ensured(list, 2, 1);
    InvalidateRect(list, NULL, 1);
    ensured(list, -1, 0);
    ensured(list, 1, 0);
    UpdateWindow(list);
    waiting("painted", list);
    SendMessageA(list, LVM_FIRST + 9u, 0, 0);
    ensured(list, -1, 0);
    ensured(list, 0, 0);
    UpdateWindow(list);
    ensured(list, -1, 0);
    closed("ensure shown", parent, list, flags);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listensure: start\r\n");
    run();
    put("listensure: end\r\n");
    ExitProcess(42);
}
