/*
 * SysListView32 の列を問う (LVM_GETCOLUMNW) と消す (LVM_DELETECOLUMN) と、画面に出した一覧の列の入れ替えを問うゲスト
 * (7-Zip File Manager のフォルダーを開く順)。場面の作り方は `listshow.h`。
 */
#include "listshow.h"

IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);

typedef struct {
    UINT mask;
    int fmt;
    int cx;
    unsigned short *text;
    int text_max;
    int subitem;
    int image;
    int order;
} ColumnW;

static unsigned short wide_name[16];

static void queried(HWND list, int index, UINT mask) {
    ColumnW column;
    int at;
    column.mask = mask;
    column.fmt = -7;
    column.cx = -7;
    column.text = wide_name;
    column.text_max = 16;
    column.subitem = -7;
    column.image = -7;
    column.order = -7;
    for (at = 0; at < 16; at++) wide_name[at] = 0;
    number(" get=", index);
    number(" mask=", (int)mask);
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 95u, (WPARAM)index, (LPARAM)&column));
    number(" fmt=", column.fmt);
    number(" cx=", column.cx);
    number(" text.max=", column.text_max);
    number(" subitem=", column.subitem);
    number(" image=", column.image);
    number(" order=", column.order);
    put(" text=");
    for (at = 0; at < 16 && wide_name[at] != 0; at++) {
        char one[2] = {(char)wide_name[at], 0};
        put(one);
    }
    put("\r\n");
}

static void texts(HWND list, int item) {
    int subitem;
    for (subitem = 0; subitem < 3; subitem++) {
        char text[64] = {0};
        Item entry = {0};
        entry.subitem = subitem;
        entry.text = text;
        entry.text_max = 64;
        number(" item=", item);
        number(" sub=", subitem);
        number(" length=", (int)SendMessageA(list, LVM_FIRST + 45u, (WPARAM)item, (LPARAM)&entry));
        put(" text=");
        put(text);
        put("\r\n");
    }
}

static void columns(HWND list) {
    int order[4] = {-7, -7, -7, -7};
    int count = (int)SendMessageA((HWND)SendMessageA(list, LVM_FIRST + 31u, 0, 0), 0x1200u, 0, 0);
    int at;
    number(" header.count=", count);
    number(" order.got=", (int)SendMessageA(list, LVM_FIRST + 59u, (WPARAM)count, (LPARAM)order));
    for (at = 0; at < 4; at++) number(" ", order[at]);
    put("\r\n");
    for (at = 0; at < count; at++) queried(list, at, 0x3Fu);
}

static void removed(HWND list, int index) {
    number(" delete=", index);
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 28u, (WPARAM)index, 0));
    put("\r\n");
    columns(list);
}

/* 見せない一覧の列を問うて消す。 */
static void hidden(HWND parent, HGDIOBJ font) {
    HWND list;
    put("== columns hidden\r\n");
    list = CreateWindowExA(0, "SysListView32", "", 0x46010241u, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 100, 0);
    column(list, 1, "Size", 70, 1);
    column(list, 2, "Kind", 70, 2);
    add(list, 0, "Docs", "10", 0);
    sub(list, 0, "dir");
    columns(list);
    queried(list, 1, 0x22u);
    queried(list, 1, 0u);
    queried(list, 3, 0x22u);
    queried(list, -1, 0x22u);
    removed(list, 3);
    removed(list, 1);
    texts(list, 0);
    removed(list, 0);
    texts(list, 0);
    removed(list, 0);
    texts(list, 0);
    column(list, 0, "Again", 90, 0);
    columns(list);
    texts(list, 0);
    DestroyWindow(list);
}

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

/* LVCF_SUBITEM で足した列と、並びを替えた列を消す。入り切らない入れ物と ANSI の問いも見る。 */
static void numbered(HWND parent, HGDIOBJ font) {
    static const char *const names[3] = {"Name", "Size", "Kind"};
    int wanted[3] = {2, 0, 1};
    char narrow[16] = {0};
    Column ansi = {0};
    ColumnW small;
    HWND list;
    int at;
    put("== columns numbered\r\n");
    list = CreateWindowExA(0, "SysListView32", "", 0x46010241u, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    for (at = 0; at < 3; at++) {
        Column entry = {0};
        entry.mask = 0x000Fu;
        entry.cx = 60 + at;
        entry.text = names[at];
        entry.subitem = at;
        say(" column=", (DWORD)SendMessageA(list, LVM_FIRST + 27u, (WPARAM)at, (LPARAM)&entry));
    }
    say(" set=", (DWORD)SendMessageA(list, LVM_FIRST + 58u, 3, (LPARAM)wanted));
    columns(list);
    small.mask = 0x4u;
    small.text = wide_name;
    small.text_max = 3;
    for (at = 0; at < 16; at++) wide_name[at] = 'x';
    say(" small=", (DWORD)SendMessageA(list, LVM_FIRST + 95u, 0, (LPARAM)&small));
    number(" 0=", wide_name[0]);
    number(" 1=", wide_name[1]);
    number(" 2=", wide_name[2]);
    number(" 3=", wide_name[3]);
    put("\r\n");
    ansi.mask = 0x000Fu;
    ansi.text = narrow;
    ansi.text_max = 16;
    say(" ansi=", (DWORD)SendMessageA(list, LVM_FIRST + 25u, 1, (LPARAM)&ansi));
    number(" fmt=", ansi.fmt);
    number(" cx=", ansi.cx);
    number(" subitem=", ansi.subitem);
    put(" text=");
    put(narrow);
    put("\r\n");
    removed(list, 1);
    removed(list, 0);
    DestroyWindow(list);
}

/* 全ての項目を消し、絵を止め、列を入れ替えて項目を足し、戻す。 */
static void replaced(HWND parent, void *images, HGDIOBJ font) {
    int flags = FOCUSED | CARET;
    HWND list = opened("columns replaced", parent, 0x46010241u, images, font, flags);
    SendMessageA(list, LVM_FIRST + 9u, 0, 0);
    say(" redraw=", (DWORD)SendMessageA(list, 0x000Bu, 0, 0));
    queried(list, 0, 0x22u);
    removed(list, 2);
    removed(list, 1);
    waiting("deleted", list);
    column(list, 1, "Total", 90, 1);
    column(list, 2, "Free", 50, 1);
    header_at("inserted", list);
    columns(list);
    add(list, 0, "Again", "1", 0);
    sub(list, 0, "22");
    waiting("added", list);
    say(" redraw=", (DWORD)SendMessageA(list, 0x000Bu, 1, 0));
    waiting("on", list);
    UpdateWindow(list);
    waiting("updated", list);
    closed("columns replaced", parent, list, flags);
}

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    hidden(parent, font);
    numbered(parent, font);
    replaced(parent, images, font);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listcolumns: start\r\n");
    run();
    put("listcolumns: end\r\n");
    ExitProcess(42);
}
