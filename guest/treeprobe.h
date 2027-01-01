/*
 * guest/treepaint.c と guest/treemouse.c が共に使う SysTreeView32 の宣言と組み立て。
 *
 * 1 cherry ( 4 date 5 elder ( 7 grape ) 6 fig )
 * 2 apple
 * 3 banana ( 8 kiwi )
 */
#ifndef SAKE_GUEST_TREEPROBE_H
#define SAKE_GUEST_TREEPROBE_H

#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int how);

#define WM_NOTIFY 0x004Eu
#define WS_CHILD 0x40000000u
#define TVM_INSERTITEMA 0x1100u
#define TVM_EXPAND 0x1102u
#define TVM_GETNEXTITEM 0x110Au
#define TVM_SELECTITEM 0x110Bu
#define TVM_GETITEMA 0x110Cu
#define TVM_GETITEMSTATE 0x1127u

typedef struct {
    UINT mask;
    HANDLE item;
    UINT state;
    UINT state_mask;
    char *text;
    int text_max;
    int image;
    int selected_image;
    int children;
    LPARAM param;
} Item;

typedef struct {
    HANDLE parent;
    HANDLE after;
    Item item;
} Insert;

typedef struct {
    HWND from;
    UINT_PTR id;
    UINT code;
} Notify;

static HWND tree;
static BOOL logging;
static HANDLE items[16];

static inline void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static inline HANDLE insert(HANDLE parent, char *text, int param, int children) {
    Insert insert = {0, 0, {0x0005u, 0, 0, 0, 0, 0, 0, 0, 0, 0}};
    insert.parent = parent;
    insert.after = (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u;
    insert.item.text = text;
    insert.item.param = param;
    if (children != 0) {
        insert.item.mask |= 0x0040u;
        insert.item.children = children;
    }
    items[param] = (HANDLE)SendMessageA(tree, TVM_INSERTITEMA, 0, (LPARAM)&insert);
    return items[param];
}

static inline void fill(void) {
    HANDLE root = (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u;
    HANDLE cherry = insert(root, "cherry", 1, 0);
    HANDLE elder;
    insert(root, "apple", 2, 0);
    insert(root, "banana", 3, 0);
    insert(cherry, "date", 4, 0);
    elder = insert(cherry, "elder", 5, 0);
    insert(cherry, "fig", 6, 0);
    insert(elder, "grape", 7, 0);
    insert(items[3], "kiwi", 8, 0);
}

static inline DWORD number(HANDLE item) {
    Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    BOOL was = logging;
    DWORD answer = 0;
    if (item == NULL) {
        return 0;
    }
    got.mask = 0x0014u;
    got.item = item;
    logging = FALSE;
    if (SendMessageA(tree, TVM_GETITEMA, 0, (LPARAM)&got)) {
        answer = (DWORD)got.param;
    } else {
        answer = 0xDEADu;
    }
    logging = was;
    return answer;
}

static inline HANDLE next(UINT which, HANDLE from) {
    return (HANDLE)SendMessageA(tree, TVM_GETNEXTITEM, which, (LPARAM)from);
}

static inline void expand(int item) {
    SendMessageA(tree, TVM_EXPAND, 2, (LPARAM)items[item]);
}

static inline void select_item(WPARAM how, int item) {
    SendMessageA(tree, TVM_SELECTITEM, how, (LPARAM)items[item]);
}

static inline HWND parent_window(WNDPROC proc, DWORD style) {
    static const DWORD init[2] = {8, 0x0002u};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    line("init", (DWORD)InitCommonControlsEx(init));
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeTreeParent";
    RegisterClassA(&wc);
    return CreateWindowExA(0, "SakeTreeParent", "parent", style, 0, 0, 300, 200, NULL, NULL, module, NULL);
}

static inline void create(HWND parent, DWORD style, int width, int height) {
    int at;
    for (at = 0; at < 16; at++) {
        items[at] = NULL;
    }
    tree = CreateWindowExA(0, "SysTreeView32", "", WS_CHILD | style, 0, 0, width, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
}

#endif
