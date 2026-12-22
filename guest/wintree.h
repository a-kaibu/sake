#ifndef SAKE_GUEST_WINTREE_H
#define SAKE_GUEST_WINTREE_H
/*
 * ウィンドウの問い合わせのゲストが使う、隠れたウィンドウの木。
 *
 *   top (WS_POPUP) ┬ left (見える) ┬ inner (見える)
 *                  │               └ second (見える、inner と重なる)
 *                  ├ right (見える、無効)
 *                  ├ veiled (WS_VISIBLE 無し)
 *                  └ glass (見える、WS_EX_TRANSPARENT、left と重なる)
 *   popup (WS_POPUP、持ち主 top)   framed (WS_OVERLAPPED、持ち主 top)   nested (WS_POPUP、持ち主 popup)
 *   lone (WS_POPUP)                gone (壊した WS_POPUP)
 *
 * ハンドルは名前で書く。
 */
#include "out.h"
#include "user.h"

#define MARK 1234u
#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WS_DISABLED 0x08000000u
#define WS_EX_TRANSPARENT 0x00000020u

enum { TOP, LEFT, INNER, SECOND, RIGHT, VEILED, GLASS, POPUP, FRAMED, NESTED, LONE, GONE, COUNT };

static HWND tree[COUNT];
static const char *const names[COUNT] = {"top", "left", "inner", "second", "right", "veiled", "glass", "popup", "framed", "nested", "lone", "gone"};

static LRESULT WINAPI tree_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static inline const char *named(HWND hwnd) {
    int i;
    if (hwnd == NULL) {
        return "null";
    }
    for (i = 0; i < COUNT; i++) {
        if (tree[i] == hwnd) {
            return names[i];
        }
    }
    return "other";
}

static HWND planted(DWORD ex_style, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    return CreateWindowExA(ex_style, "SakeTreeClass", "", style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void plant(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = tree_proc;
    wc.class_extra = 0;
    wc.window_extra = 8;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeTreeClass";
    RegisterClassA(&wc);
    tree[TOP] = planted(0, WS_POPUP, 100, 100, 200, 120, NULL);
    tree[LEFT] = planted(0, WS_CHILD | WS_VISIBLE, 10, 10, 60, 60, tree[TOP]);
    tree[INNER] = planted(0, WS_CHILD | WS_VISIBLE, 5, 5, 30, 30, tree[LEFT]);
    tree[SECOND] = planted(0, WS_CHILD | WS_VISIBLE, 20, 20, 30, 30, tree[LEFT]);
    tree[RIGHT] = planted(0, WS_CHILD | WS_VISIBLE | WS_DISABLED, 100, 10, 40, 40, tree[TOP]);
    tree[VEILED] = planted(0, WS_CHILD, 150, 10, 40, 40, tree[TOP]);
    tree[GLASS] = planted(WS_EX_TRANSPARENT, WS_CHILD | WS_VISIBLE, 50, 50, 40, 40, tree[TOP]);
    tree[POPUP] = planted(0, WS_POPUP, 0, 0, 10, 10, tree[TOP]);
    tree[FRAMED] = planted(0, 0, 0, 0, 200, 100, tree[TOP]);
    tree[NESTED] = planted(0, WS_POPUP, 0, 0, 10, 10, tree[POPUP]);
    tree[LONE] = planted(0, WS_POPUP, 0, 0, 10, 10, NULL);
    tree[GONE] = planted(0, WS_POPUP, 0, 0, 10, 10, NULL);
    DestroyWindow(tree[GONE]);
}

#endif
