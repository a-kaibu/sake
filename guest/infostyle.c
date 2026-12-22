/*
 * 様式ごとの GetWindowInfo (user32) の欄: 隠れた最上位のウィンドウの、枠・題・スクロールバーの様式と拡張の様式の組。
 * 各行は CreateWindowExA へ渡した拡張の様式と様式、GetWindowInfo の全ての欄 (クラスのアトムは RegisterClassA の答えと等しいかだけ)、
 * GetWindowLongA の様式と拡張の様式。その後で、見せた子と隠した子の拡張の様式の移り変わり。
 */
#include "wintree.h"

IMPORT BOOL WINAPI GetWindowInfo(HWND hwnd, DWORD *info);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

static void info(HWND hwnd) {
    DWORD fields[15];
    int i;
    fields[0] = 60;
    if (GetWindowInfo(hwnd, fields) == 0) {
        put(" none\r\n");
        return;
    }
    for (i = 0; i < 14; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put((fields[14] & 0xFFFFu) == GetClassLongA(hwnd, -32) ? " atom " : " other ");
    put_hex(fields[14] >> 16);
    put(" long ");
    put_hex((DWORD)GetWindowLongA(hwnd, -16));
    put(" ");
    put_hex((DWORD)GetWindowLongA(hwnd, -20));
    put("\r\n");
}

static void styled(DWORD ex_style, DWORD style) {
    HWND hwnd = planted(ex_style, style, 40, 50, 300, 200, NULL);
    put_hex(ex_style);
    put(" ");
    put_hex(style);
    info(hwnd);
    DestroyWindow(hwnd);
}

static void state(const char *name, HWND hwnd) {
    put(name);
    info(hwnd);
}

void entry(void) {
    static const DWORD styles[] = {WS_POPUP, 0x80800000u, 0x80400000u, 0x80040000u, 0x80C00000u, 0x80C80000u, 0, 0x00CF0000u, 0x00C80000u, 0x00CA0000u, 0x80840000u, 0x80440000u};
    static const DWORD ex_styles[] = {0x200u, 0x20000u, 0x1u, 0x100u, 0x80u, 0x8u, 0x20201u};
    int i;
    plant();
    put("infostyle: start\r\n");
    for (i = 0; i < (int)(sizeof(styles) / sizeof(styles[0])); i++) {
        styled(0, styles[i]);
    }
    for (i = 0; i < (int)(sizeof(ex_styles) / sizeof(ex_styles[0])); i++) {
        styled(ex_styles[i], WS_POPUP);
        styled(ex_styles[i], 0x00CF0000u);
    }
    state("veiled.before", tree[VEILED]);
    ShowWindow(tree[VEILED], 5);
    state("veiled.shown", tree[VEILED]);
    ShowWindow(tree[VEILED], 0);
    state("veiled.hidden", tree[VEILED]);
    ShowWindow(tree[LEFT], 0);
    state("left.hidden", tree[LEFT]);
    state("inner.under_hidden", tree[INNER]);
    ShowWindow(tree[LEFT], 5);
    state("left.again", tree[LEFT]);
    put("infostyle: end\r\n");
    ExitProcess(42);
}
