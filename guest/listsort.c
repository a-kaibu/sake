/*
 * SysListView32 の LVM_SORTITEMS を問うゲスト。
 *
 * 利用者の値を持つ項目を W で足して並べ替え、比べる関数の呼ばれた組、並べ替えた後の利用者の値と状態、親が受けた知らせを
 * 書く (7-Zip File Manager はファイルを足した後に並べ替える)。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define LVM_GETITEMCOUNT 0x1004u
#define LVM_DELETEALLITEMS 0x1009u
#define LVM_GETNEXTITEM 0x100Cu
#define LVM_SETITEMSTATE 0x102Bu
#define LVM_GETITEMSTATE 0x102Cu
#define LVM_SORTITEMS 0x1030u
#define LVM_GETSELECTIONMARK 0x1042u
#define LVM_GETITEMW 0x104Bu
#define LVM_INSERTITEMW 0x104Du
#define LVM_INSERTCOLUMNW 0x1061u
#define ICC_LISTVIEW_CLASSES 0x0001u

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    void *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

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
static BOOL logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x004Eu) {
        const DWORD *words = (const DWORD *)lparam;
        put_value("  told code", words[sizeof(void *) == 4 ? 2 : 4]);
        put("\r\n");
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 値の下の四ビットを除いて比べる (同じ値の項目の順が分かるように)。 */
static int CALLBACK compare(LPARAM first, LPARAM second, LPARAM sort) {
    put_value("  compare", (DWORD)first);
    put_value(" with", (DWORD)second);
    put_value(" sort", (DWORD)sort);
    put("\r\n");
    return (int)(first >> 4) - (int)(second >> 4);
}

static void add(int row, LPARAM value) {
    static const WCHAR text[] = {'i', 0};
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.mask = 1u | 4u;
    item.item = row;
    item.text = (void *)text;
    item.param = value;
    SendMessageW(list, LVM_INSERTITEMW, 0, (LPARAM)&item);
}

static void state_of(int row, UINT state) {
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.state = state;
    item.state_mask = state;
    SendMessageW(list, LVM_SETITEMSTATE, (WPARAM)row, (LPARAM)&item);
}

static void report(void) {
    int count = (int)SendMessageW(list, LVM_GETITEMCOUNT, 0, 0);
    int row;
    for (row = 0; row < count; row++) {
        Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
        item.mask = 4u;
        item.item = row;
        SendMessageW(list, LVM_GETITEMW, 0, (LPARAM)&item);
        put_value("  row", (DWORD)item.param);
        put_value(" state", (DWORD)SendMessageW(list, LVM_GETITEMSTATE, (WPARAM)row, 0xF));
        put("\r\n");
    }
    put_value("  mark", (DWORD)SendMessageW(list, LVM_GETSELECTIONMARK, 0, 0));
    put("\r\n");
}

static void sorted(const char *name, const int *values, int count, int focused, int selected) {
    int row;
    logging = FALSE;
    SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
    for (row = 0; row < count; row++) {
        add(row, values[row]);
    }
    if (focused >= 0) {
        state_of(focused, 1u);
    }
    if (selected >= 0) {
        state_of(selected, 2u);
    }
    put("== ");
    put(name);
    put("\r\n");
    logging = TRUE;
    put_value("answer", (DWORD)SendMessageW(list, LVM_SORTITEMS, 0x55, (LPARAM)compare));
    put("\r\n");
    logging = FALSE;
    report();
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    static const WCHAR cls[] = {'S', 'y', 's', 'L', 'i', 's', 't', 'V', 'i', 'e', 'w', '3', '2', 0};
    static const WCHAR head[] = {'c', 0};
    static const int two[] = {0x20, 0x10};
    static const int ordered[] = {0x10, 0x20, 0x30, 0x40, 0x50};
    static const int reversed[] = {0x50, 0x40, 0x30, 0x20, 0x10};
    static const int ties[] = {0x21, 0x12, 0x23, 0x14, 0x25, 0x16, 0x27};
    static const int mixed[] = {0x60, 0x20, 0x80, 0x10, 0x90, 0x50, 0x30, 0x70, 0x40, 0xB0, 0xA0, 0xD0, 0xC0};
    const Column column = {6, 0, 80, head, 0, 0, 0, 0};
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeSortParent"};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitCommonControlsEx(init);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeSortParent", "parent", 0x00CF0000u, 0, 0, 500, 300, NULL, NULL, wc.instance, NULL);
    list = CreateWindowExW(0, cls, NULL, 0x40000001u, 0, 0, 400, 200, parent, (HMENU)7, wc.instance, NULL);
    SendMessageW(list, LVM_INSERTCOLUMNW, 0, (LPARAM)&column);
    sorted("none", two, 0, -1, -1);
    sorted("one", two, 1, 0, -1);
    sorted("two", two, 2, 0, 1);
    sorted("ordered", ordered, 5, -1, -1);
    sorted("reversed", reversed, 5, 1, 3);
    sorted("ties", ties, 7, -1, -1);
    sorted("mixed", mixed, 13, 2, 2);
    ExitProcess(42);
}
