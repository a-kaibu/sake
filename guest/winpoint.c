/*
 * 点の下の子のウィンドウ (user32 の ChildWindowFromPoint・ChildWindowFromPointEx・RealChildWindowFromPoint) の答えと最後のエラー。
 * 木は guest/wintree.h。子の角の内と外、重なり、見えない子・無効の子・透き通る子、旗の全ての組、孫、無いウィンドウ。
 */
#include "wintree.h"

IMPORT HWND WINAPI ChildWindowFromPoint(HWND parent, POINT point);
IMPORT HWND WINAPI ChildWindowFromPointEx(HWND parent, POINT point, UINT flags);
IMPORT HWND WINAPI RealChildWindowFromPoint(HWND parent, POINT point);

static void told(HWND got) {
    DWORD error = GetLastError();
    put(" ");
    put(named(got));
    if (error != MARK) {
        put(":");
        put_hex(error);
    }
}

static void probe(int parent, LONG x, LONG y) {
    POINT point;
    UINT flags;
    point.x = x;
    point.y = y;
    put(names[parent]);
    put(" ");
    put_hex((DWORD)x);
    put(",");
    put_hex((DWORD)y);
    put(" plain");
    SetLastError(MARK);
    told(ChildWindowFromPoint(tree[parent], point));
    put(" real");
    SetLastError(MARK);
    told(RealChildWindowFromPoint(tree[parent], point));
    put(" flags");
    for (flags = 0; flags < 9; flags++) {
        SetLastError(MARK);
        told(ChildWindowFromPointEx(tree[parent], point, flags));
    }
    put("\r\n");
}

void entry(void) {
    static const POINT points[] = {{0, 0}, {10, 10}, {9, 10}, {10, 9}, {69, 69}, {70, 70}, {49, 49}, {50, 50}, {60, 60}, {89, 89}, {90, 90}, {100, 10}, {139, 49}, {140, 49}, {120, 30}, {150, 10}, {170, 30}, {199, 119}, {200, 119}, {199, 120}, {-1, 0}, {0, -1}, {1000, 1000}, {-40000, 5}, {65546, 10}};
    static const POINT inside[] = {{0, 0}, {5, 5}, {20, 20}, {34, 34}, {35, 35}, {49, 49}, {50, 50}, {59, 59}, {60, 60}, {-1, -1}};
    static const int odd[] = {INNER, RIGHT, VEILED, POPUP, FRAMED, LONE, GONE};
    POINT zero;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("winpoint: start\r\n");
    for (i = 0; i < (int)(sizeof(points) / sizeof(points[0])); i++) {
        probe(TOP, points[i].x, points[i].y);
    }
    for (i = 0; i < (int)(sizeof(inside) / sizeof(inside[0])); i++) {
        probe(LEFT, inside[i].x, inside[i].y);
    }
    for (i = 0; i < (int)(sizeof(odd) / sizeof(odd[0])); i++) {
        probe(odd[i], 0, 0);
        probe(odd[i], 5, 5);
        probe(odd[i], 300, 5);
    }
    zero.x = 0;
    zero.y = 0;
    put("null plain");
    SetLastError(MARK);
    told(ChildWindowFromPoint(NULL, zero));
    put(" real");
    SetLastError(MARK);
    told(RealChildWindowFromPoint(NULL, zero));
    put(" flags");
    SetLastError(MARK);
    told(ChildWindowFromPointEx(NULL, zero, 0));
    tree[GONE] = planted(0, WS_CHILD | WS_VISIBLE | 7u, 0, 0, 5, 5, tree[LONE]);
    tree[SECOND] = planted(0, WS_CHILD | WS_VISIBLE, 0, 0, 5, 5, tree[LONE]);
    put("\r\nboxed\r\n");
    probe(LONE, 2, 2);
    put("winpoint: end\r\n");
    ExitProcess(42);
}
