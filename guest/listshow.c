/*
 * 画面に出した SysListView32 (レポート表示、7-Zip File Manager の様式と拡張様式 0x10) と見出しの大きさと絵と、親が受けるメッセージを問う
 * ゲスト。列を置いてから見せ、クライアントの画素を行ごとの (色:数) で書く。フォーカスは置かない (前面かで変わる)。
 */
#include "listshow.h"

/* 項目の無い一覧。 */
static void scene(const char *name, HWND parent, DWORD style, HGDIOBJ font) {
    HWND list;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, LVM_FIRST + 54u, 0, 0x10);
    /* 字形が同じになるように、埋め込みの白黒のフォントで描かせる。 */
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    column(list, 1, "Size", 80, 1);
    watching = 1;
    put("show\r\n");
    ShowWindow(list, 5);
    header_at("shown", list);
    UpdateWindow(list);
    header_at("painted", list);
    dumped(name, list);
    put("redraw\r\n");
    InvalidateRect(list, NULL, 1);
    UpdateWindow(list);
    watching = 0;
    dumped(name, list);
    DestroyWindow(list);
}

static void placed(HWND list) {
    RECT rect = {0, 0, 0, 0};
    number(" rect=", (int)SendMessageA(list, LVM_FIRST + 14u, 0, (LPARAM)&rect));
    number(" left=", (int)rect.left);
    number(" top=", (int)rect.top);
    number(" right=", (int)rect.right);
    number(" bottom=", (int)rect.bottom);
    number(" top.index=", (int)SendMessageA(list, LVM_FIRST + 39u, 0, 0));
    number(" page=", (int)SendMessageA(list, LVM_FIRST + 40u, 0, 0));
    put("\r\n");
}

/* 隠れた親 (子のウィンドウ) に WS_VISIBLE で作った一覧の見出しの大きさと、親を見せた後の絵。 */
static void sized(const char *name, HWND top, int fonted, int late, HGDIOBJ font) {
    HWND list;
    HWND parent = CreateWindowExA(0, "SakeListShow", "panel", 0x40000000u, 0, 0, WIDTH, HEIGHT, top, NULL, GetModuleHandleA(NULL), NULL);
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", 0x56010241u, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    header_at("created", list);
    if (fonted) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    header_at("one column", list);
    column(list, 1, "Size", 80, 1);
    header_at("two columns", list);
    if (late) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    header_at("font", list);
    add(list, 0, "Docs", "10", 0);
    header_at("item", list);
    MoveWindow(list, 0, 0, 200, HEIGHT, 1);
    header_at("narrowed", list);
    MoveWindow(list, 0, 0, WIDTH, HEIGHT, 1);
    header_at("widened", list);
    placed(list);
    SendMessageA(list, LVM_FIRST + 8u, 0, 0);
    watching = 1;
    ShowWindow(parent, 5);
    header_at("parent shown", list);
    UpdateWindow(parent);
    watching = 0;
    header_at("parent painted", list);
    if (fonted || late) dumped(name, list);
    DestroyWindow(parent);
}

/* 隠れた一覧 (見せるまで見出しを置かない) と WS_VISIBLE の一覧の、拡張様式とフォントの順ごとの行の場所。 */
static void rows_at(const char *name, HWND parent, DWORD style, DWORD extended, int fonted, HGDIOBJ font) {
    HWND list;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    if (extended != 0) SendMessageA(list, LVM_FIRST + 54u, 0, (LPARAM)extended);
    if (fonted) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    add(list, 0, "Docs", "", 0);
    add(list, 1, "Test", "", 0);
    rects(list, 4);
    ShowWindow(list, 5);
    header_at("shown", list);
    UpdateWindow(list);
    rects(list, 4);
    DestroyWindow(list);
}

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    sized("visible in hidden, font first", parent, 1, 0, font);
    sized("visible in hidden, no font", parent, 0, 0, font);
    sized("visible in hidden, font late", parent, 0, 1, font);
    unicode = 1;
    sized("wide parent", parent, 1, 0, font);
    unicode = 0;
    scene("empty", parent, 0x46010241u, font);
    rows_at("hidden plain", parent, 0x46010241u, 0, 1, font);
    rows_at("hidden extended", parent, 0x46010241u, 0x10, 1, font);
    listed("items", parent, 0x46010241u, images, font, 0);
    listed("no images", parent, 0x46010241u, NULL, font, 0);
    listed("selected", parent, 0x46010241u, images, font, SELECTED);
    listed("selected always", parent, 0x46010249u, images, font, SELECTED);
    listed("focused", parent, 0x46010241u, images, font, SELECTED | FOCUSED);
    listed("caret", parent, 0x46010241u, images, font, FOCUSED | CARET);
    listed("lone selection", parent, 0x46010241u, images, font, FOCUSED | LONE);
    listed("callback text", parent, 0x46010241u, images, font, CALLTEXT);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listshow: start\r\n");
    run();
    put("listshow: end\r\n");
    ExitProcess(42);
}
