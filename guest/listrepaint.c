/*
 * 画面に出した SysListView32 の、キーと項目の書き換えの後の描き直しを問うゲスト。場面の作り方は `listshow.h`。
 */
#include "listshow.h"

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    listed("keys", parent, 0x46010241u, images, font, FOCUSED | CARET | KEYS);
    listed("edits", parent, 0x46010241u, images, font, FOCUSED | CARET | EDITS);
    listed("refill", parent, 0x46010241u, images, font, FOCUSED | CARET | REFILL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listrepaint: start\r\n");
    run();
    put("listrepaint: end\r\n");
    ExitProcess(42);
}
