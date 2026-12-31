/*
 * SysListView32 の列の並び順 (LVCF_ORDER の iOrder と LVM_GETCOLUMNORDERARRAY) を問うゲスト。
 *
 * 隠れた一覧に W で列を足し (7-Zip File Manager は LVCF_ORDER を立てる)、足すたびに並び順と各列の幅を書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define LVM_DELETECOLUMN 0x101Cu
#define LVM_GETCOLUMNWIDTH 0x101Du
#define LVM_GETITEMCOUNT 0x1004u
#define LVM_SETITEMCOUNT 0x102Fu
#define LVM_INSERTITEMW 0x104Du
#define LVM_SETCOLUMNORDERARRAY 0x103Au
#define LVM_GETCOLUMNORDERARRAY 0x103Bu
#define LVM_INSERTCOLUMNW 0x1061u
#define ICC_LISTVIEW_CLASSES 0x0001u

/* LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM と、それに LVCF_ORDER を足したもの。 */
#define PLACED 0x000Fu
#define ORDERED 0x002Fu

typedef struct {
    UINT mask;
    int format;
    int cx;
    const void *text;
    int text_max;
    int subitem;
    int image;
    int order;
} Column;

static HWND list;
/* 足せた列の数。 */
static int columns;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 並び順と、列の番号ごとの幅を書く。 */
static void report(void) {
    static int order[8];
    int at;
    int count;
    for (at = 0; at < 8; at++) {
        order[at] = -1;
    }
    count = columns;
    put_value("  count", (DWORD)count);
    put_value(" order.answer", (DWORD)SendMessageW(list, LVM_GETCOLUMNORDERARRAY, (WPARAM)count, (LPARAM)order));
    for (at = 0; at < count; at++) {
        put_value(" o", (DWORD)order[at]);
    }
    for (at = 0; at < count; at++) {
        put_value(" w", (DWORD)SendMessageW(list, LVM_GETCOLUMNWIDTH, (WPARAM)at, 0));
    }
    put("\r\n");
}

/* 列の数と違う数で並び順を問う。 */
static void asked(const char *name, int count) {
    static int order[8];
    int at;
    for (at = 0; at < 8; at++) {
        order[at] = -1;
    }
    put(name);
    put_value(" answer", (DWORD)SendMessageW(list, LVM_GETCOLUMNORDERARRAY, (WPARAM)count, (LPARAM)order));
    for (at = 0; at < 4; at++) {
        put_value(" o", (DWORD)order[at]);
    }
    put("\r\n");
}

/* 並び順を `first`・`second`・`third` の先頭 `count` 個で置く。 */
static void placed(const char *name, int count, int first, int second, int third) {
    static int order[4];
    order[0] = first;
    order[1] = second;
    order[2] = third;
    order[3] = 3;
    put(name);
    put_value(" answer", (DWORD)SendMessageW(list, LVM_SETCOLUMNORDERARRAY, (WPARAM)count, (LPARAM)order));
    put("\r\n");
    report();
}

/* 項目の数を `count` と告げる (7-Zip File Manager は項目を足す前に告げる)。 */
static void reserved(const char *name, WPARAM count, LPARAM flags) {
    put(name);
    put_value(" answer", (DWORD)SendMessageW(list, LVM_SETITEMCOUNT, count, flags));
    put_value(" count", (DWORD)SendMessageW(list, LVM_GETITEMCOUNT, 0, 0));
    put("\r\n");
}

/* 文字だけの項目を末尾に足す (LVITEMW の mask は LVIF_TEXT)。 */
static void item(int row) {
    static const WCHAR text[] = {'i', 0};
    static WPARAM item[16];
    int *words = (int *)item;
    words[0] = 1;
    words[1] = row;
    item[sizeof(WPARAM) == 4 ? 5 : 3] = (WPARAM)text;
    put_value("item answer", (DWORD)SendMessageW(list, LVM_INSERTITEMW, 0, (LPARAM)item));
    put("\r\n");
}

static void insert(const char *name, int index, UINT mask, int width, int order) {
    static const WCHAR text[] = {'c', 0};
    Column column = {0, 0, 0, NULL, 0, 0, 0, 0};
    LRESULT answer;
    column.mask = mask;
    column.cx = width;
    column.text = text;
    column.subitem = index;
    column.order = order;
    put(name);
    answer = SendMessageW(list, LVM_INSERTCOLUMNW, (WPARAM)index, (LPARAM)&column);
    columns += answer >= 0;
    put_value(" answer", (DWORD)answer);
    put("\r\n");
    report();
}

static void fresh(HWND parent, const char *name) {
    static const WCHAR cls[] = {'S', 'y', 's', 'L', 'i', 's', 't', 'V', 'i', 'e', 'w', '3', '2', 0};
    if (list != NULL) {
        DestroyWindow(list);
    }
    columns = 0;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExW(0, cls, NULL, 0x40000001u, 0, 0, 400, 200, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HWND parent;
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeOrderParent"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitCommonControlsEx(init);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeOrderParent", "parent", 0x00CF0000u, 0, 0, 500, 300, NULL, NULL, wc.instance, NULL);
    fresh(parent, "sequence");
    insert("first", 0, ORDERED, 40, 0);
    insert("second", 1, ORDERED, 50, 1);
    insert("third", 2, ORDERED, 60, 2);
    asked("short", 2);
    asked("long", 4);
    asked("none", 0);
    fresh(parent, "reversed");
    insert("first", 0, ORDERED, 40, 0);
    insert("second", 1, ORDERED, 50, 0);
    insert("third", 2, ORDERED, 60, 1);
    fresh(parent, "middle");
    insert("first", 0, PLACED, 40, 0);
    insert("second", 1, PLACED, 50, 0);
    insert("third", 1, PLACED, 60, 0);
    insert("fourth", 0, PLACED, 70, 0);
    fresh(parent, "outside");
    insert("far", 0, ORDERED, 40, 5);
    insert("past", 1, ORDERED, 60, 3);
    fresh(parent, "mixed");
    insert("first", 0, ORDERED, 40, 0);
    insert("second", 1, ORDERED, 50, 0);
    insert("placed.end", 2, PLACED, 60, 0);
    insert("placed.middle", 1, PLACED, 70, 0);
    insert("ordered.front", 0, ORDERED, 80, 2);
    fresh(parent, "set");
    insert("first", 0, ORDERED, 40, 0);
    insert("second", 1, ORDERED, 50, 1);
    insert("third", 2, ORDERED, 60, 2);
    placed("rotated", 3, 2, 0, 1);
    placed("short", 2, 1, 0, 2);
    placed("long", 4, 0, 1, 2);
    placed("none", 0, 0, 1, 2);
    insert("after", 1, ORDERED, 70, 1);
    fresh(parent, "reserve");
    insert("first", 0, ORDERED, 40, 0);
    reserved("empty", 4, 0);
    item(0);
    item(1);
    item(2);
    reserved("fewer", 1, 0);
    reserved("zero", 0, 0);
    reserved("more", 100, 2);
    ExitProcess(42);
}
