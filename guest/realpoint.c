/*
 * RealChildWindowFromPoint と ChildWindowFromPoint (user32) が子の手続きへ送るメッセージ。子の手続きは WM_NCHITTEST に、決めた子なら
 * HTTRANSPARENT を返し、受けたメッセージを全て書く。木は guest/wintree.h で、手続きだけを替える。
 */
#include "wintree.h"

IMPORT HWND WINAPI ChildWindowFromPoint(HWND parent, POINT point);
IMPORT HWND WINAPI RealChildWindowFromPoint(HWND parent, POINT point);

static HWND clear[2];

static LRESULT WINAPI heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    put("  ");
    put(named(hwnd));
    put(" msg=");
    put_hex(msg);
    put(" wparam=");
    put_hex(wparam);
    put(" lparam=");
    put_hex((DWORD)lparam);
    put("\r\n");
    SetLastError(0x77);
    if (msg == 0x0084u && (hwnd == clear[0] || hwnd == clear[1])) {
        return -1;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void probe(const char *name, int parent, LONG x, LONG y) {
    POINT point;
    HWND got;
    DWORD error;
    point.x = x;
    point.y = y;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    got = ChildWindowFromPoint(tree[parent], point);
    error = GetLastError();
    put("  plain=");
    put(named(got));
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
    got = RealChildWindowFromPoint(tree[parent], point);
    error = GetLastError();
    put("  real=");
    put(named(got));
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    for (i = 0; i < COUNT; i++) {
        if (i != GONE) {
            SetWindowLongA(tree[i], -4, (LONG)heard);
        }
    }
    put("realpoint: start\r\n");
    probe("over", TOP, 55, 55);
    probe("glass", TOP, 75, 75);
    probe("right", TOP, 110, 20);
    probe("veiled", TOP, 160, 20);
    probe("none", TOP, 5, 5);
    probe("outside", TOP, 500, 5);
    clear[0] = tree[LEFT];
    probe("left_clear", TOP, 55, 55);
    clear[1] = tree[GLASS];
    probe("both_clear", TOP, 55, 55);
    probe("glass_clear", TOP, 75, 75);
    clear[0] = tree[INNER];
    clear[1] = tree[SECOND];
    probe("inner_clear", LEFT, 25, 25);
    clear[0] = tree[TOP];
    probe("parent_clear", TOP, 5, 5);
    put("realpoint: end\r\n");
    for (i = 0; i < COUNT; i++) {
        if (i != GONE) {
            SetWindowLongA(tree[i], -4, (LONG)tree_proc);
        }
    }
    ExitProcess(42);
}
