/*
 * 画面に出した SysListView32 が入りきらない項目を持つときのスクロールバーと、スクロールで描き直す所を問うゲスト
 * (7-Zip File Manager で項目の多いフォルダーを開いた後の順)。場面の作り方は `listshow.h`。
 */
#include "listbars.h"

static void run(void) {
    boxes = 1;
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    int flags = FOCUSED | CARET;
    HWND list = opened("scroll", parent, 0x46010241u, images, font, flags);
    int index;
    state("three", list);
    put("add\r\n");
    for (index = 3; index < 9; index++) {
        add(list, index, index & 1 ? "Odd" : "Even", "1", index & 1);
        state("inserted", list);
    }
    step("nine", list);
    put("ensure\r\n");
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 19u, 8, 0));
    step("ensured", list);
    put("key home\r\n");
    SendMessageA(list, 0x0100u, 0x24u, 0);
    step("home", list);
    put("key pagedown\r\n");
    SendMessageA(list, 0x0100u, 0x22u, 0);
    step("pagedown", list);
    put("key down\r\n");
    SendMessageA(list, 0x0100u, 0x28u, 0);
    step("down", list);
    put("key end\r\n");
    SendMessageA(list, 0x0100u, 0x23u, 0);
    step("end", list);
    put("delete all\r\n");
    SendMessageA(list, LVM_FIRST + 9u, 0, 0);
    step("emptied", list);
    watching = 0;
    if (flags & FOCUSED) SetFocus(parent);
    DestroyWindow(list);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listscroll: start\r\n");
    run();
    put("listscroll: end\r\n");
    ExitProcess(42);
}
