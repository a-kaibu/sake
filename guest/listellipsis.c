/*
 * SysListView32 の列の内側に入らない文字の省き方を問うゲスト (7-Zip File Manager の長い名前)。場面の作り方は `listshow.h`。
 */
#include "listshow.h"

static const char *const texts[6] = {"7-Zip Translations", "abcdefghijklmnop", "WWWW", "a b  c d e f g h", "Wi", "."};

static void narrow(HWND parent, void *images, HGDIOBJ font, const char *name, int first, int second, int third, int chosen) {
    HWND list;
    int item;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", 0x46010241u, 0, 0, WIDTH, HEIGHT + 34, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, LVM_FIRST + 54u, 0, 0x10);
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    if (images != NULL) SendMessageA(list, LVM_FIRST + 3u, 1, (LPARAM)images);
    column(list, 0, "Heading of the first", first, 0);
    column(list, 1, "Heading on the right", second, 1);
    column(list, 2, "Heading in the middle", third, 2);
    for (item = 0; item < 6; item++) {
        add(list, item, texts[item], texts[item], 0);
        sub(list, item, texts[item]);
    }
    if (chosen) {
        Item state = {0};
        state.state = 3;
        state.state_mask = 3;
        SendMessageA(list, LVM_FIRST + 43u, 1, (LPARAM)&state);
    }
    ShowWindow(list, 5);
    if (chosen) SetFocus(list);
    UpdateWindow(list);
    dumped(name, list);
    if (chosen) SetFocus(parent);
    DestroyWindow(list);
}

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    narrow(parent, NULL, font, "wide cuts", 90, 70, 60, 0);
    narrow(parent, NULL, font, "narrow cuts", 40, 30, 24, 0);
    narrow(parent, NULL, font, "slivers", 20, 14, 8, 0);
    narrow(parent, images, font, "cuts beside icons", 70, 49, 37, 0);
    narrow(parent, NULL, font, "sliver first", 8, 60, 14, 0);
    narrow(parent, NULL, font, "sliver middle", 60, 8, 60, 0);
    narrow(parent, NULL, font, "cut chosen", 60, 40, 30, 1);
    narrow(parent, images, font, "cut chosen beside icons", 40, 40, 30, 1);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listellipsis: start\r\n");
    run();
    put("listellipsis: end\r\n");
    ExitProcess(42);
}
