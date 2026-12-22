/*
 * GetLastActivePopup (user32) が、最後に活性だった持たれるウィンドウが無くなるか隠れた後に返すもの。持たれるウィンドウが活性のうちに、
 * または別のウィンドウが活性のときに、壊すか隠すかを替え、持ち主・持ち主の持ち主の答えを書く。
 */
#include "wintree.h"

IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

static void one(int of) {
    HWND got;
    DWORD error;
    SetLastError(MARK);
    got = GetLastActivePopup(tree[of]);
    error = GetLastError();
    put(" ");
    put(names[of]);
    put("=");
    put(named(got));
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
}

static void state(const char *name) {
    put(name);
    put(" active=");
    put(named(GetActiveWindow()));
    one(TOP);
    if (tree[POPUP] != NULL) {
        one(POPUP);
    }
    if (tree[NESTED] != NULL) {
        one(NESTED);
    }
    one(LONE);
    put("\r\n");
}

static void again(void) {
    if (tree[POPUP] == NULL) {
        tree[POPUP] = planted(0, WS_POPUP, 0, 0, 10, 10, tree[TOP]);
    }
    if (tree[NESTED] == NULL) {
        tree[NESTED] = planted(0, WS_POPUP, 0, 0, 10, 10, tree[POPUP]);
    }
    ShowWindow(tree[POPUP], 5);
    ShowWindow(tree[NESTED], 5);
    SetFocus(tree[POPUP]);
}

static void gone(int of) {
    DestroyWindow(tree[of]);
    tree[of] = NULL;
}

void entry(void) {
    static const int extra[] = {LEFT, INNER, SECOND, RIGHT, VEILED, GLASS, FRAMED};
    HWND lost;
    int i;
    plant();
    lost = tree[GONE];
    for (i = 0; i < 7; i++) {
        DestroyWindow(tree[extra[i]]);
        tree[extra[i]] = NULL;
    }
    tree[GONE] = NULL;
    put("lastpopup: start\r\n");
    ShowWindow(tree[TOP], 5);
    ShowWindow(tree[LONE], 5);
    state("shown");
    again();
    state("popup.active");
    gone(NESTED);
    state("nested.gone");
    SetFocus(tree[LONE]);
    state("popup.behind");
    ShowWindow(tree[POPUP], 0);
    state("popup.hidden");
    gone(POPUP);
    state("popup.gone");
    again();
    SetFocus(tree[NESTED]);
    state("nested.active");
    SetFocus(tree[LONE]);
    state("nested.behind");
    gone(NESTED);
    state("nested.behind.gone");
    again();
    SetFocus(tree[NESTED]);
    SetFocus(tree[LONE]);
    DestroyWindow(tree[POPUP]);
    tree[POPUP] = NULL;
    tree[NESTED] = NULL;
    state("popup.behind.gone");
    again();
    SetFocus(tree[TOP]);
    state("top.active");
    SetFocus(tree[POPUP]);
    gone(POPUP);
    tree[NESTED] = NULL;
    state("popup.active.gone");
    SetLastError(MARK);
    put(GetLastActivePopup(lost) == NULL ? "lost=null error=" : "lost=other error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    put(GetLastActivePopup(NULL) == NULL ? "\r\nnull=null error=" : "\r\nnull=other error=");
    put_hex(GetLastError());
    put("\r\nlastpopup: end\r\n");
    ExitProcess(42);
}
