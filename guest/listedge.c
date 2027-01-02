/*
 * WS_EX_CLIENTEDGE の縁を持つ SysListView32 のスクロールバーを問うゲスト (7-Zip File Manager でドライブを開いた後の順:
 * 列の幅の和がクライアントを超えて見せた時から横の棒があり、項目が増えて縦の棒が出る)。場面の作り方は `listshow.h`。
 */
#include "listbars.h"

static void run(void) {
    boxes = 1;
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    int flags = FOCUSED | CARET;
    HWND list;
    int index;
    list_ex = 0x00000200u;
    list = opened("edge", parent, 0x46010241u, images, font, flags);
    step("three", list);
    put("add\r\n");
    for (index = 3; index < 7; index++) {
        add(list, index, index & 1 ? "Odd" : "Even", "1", index & 1);
        state("inserted", list);
    }
    step("many", list);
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
    put("listedge: start\r\n");
    run();
    put("listedge: end\r\n");
    ExitProcess(42);
}
