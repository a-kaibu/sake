/*
 * GetLastActivePopup (user32) が、最後に活性だった持たれるウィンドウが無くなった後に返すもの。隠れた持ち主に持たれるウィンドウを見せて
 * 活性にし、壊すたびに、持ち主・持ち主の持ち主の答えを書く。
 */
#include "wintree.h"

IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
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
    if (tree[TOP] != NULL) {
        one(TOP);
    }
    if (tree[POPUP] != NULL) {
        one(POPUP);
    }
    if (tree[NESTED] != NULL) {
        one(NESTED);
    }
    one(LONE);
    put("\r\n");
}

static void gone(int of) {
    DestroyWindow(tree[of]);
    tree[of] = NULL;
}

void entry(void) {
    static const int extra[] = {LEFT, INNER, SECOND, RIGHT, VEILED, GLASS, FRAMED};
    HWND lost;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    lost = tree[GONE];
    for (i = 0; i < 7; i++) {
        DestroyWindow(tree[extra[i]]);
        tree[extra[i]] = NULL;
    }
    tree[GONE] = NULL;
    put("lastpopup: start\r\n");
    state("hidden");
    ShowWindow(tree[NESTED], 5);
    state("nested.active");
    gone(NESTED);
    state("nested.gone");
    ShowWindow(tree[POPUP], 5);
    state("popup.active");
    gone(POPUP);
    state("popup.gone");
    tree[POPUP] = planted(0, WS_POPUP, 0, 0, 10, 10, tree[TOP]);
    ShowWindow(tree[POPUP], 5);
    state("popup.again");
    DestroyWindow(tree[TOP]);
    tree[TOP] = NULL;
    tree[POPUP] = NULL;
    state("top.gone");
    SetLastError(MARK);
    put(GetLastActivePopup(lost) == NULL ? "lost=null error=" : "lost=other error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    put(GetLastActivePopup(NULL) == NULL ? "\r\nnull=null error=" : "\r\nnull=other error=");
    put_hex(GetLastError());
    put("\r\nlastpopup: end\r\n");
    ExitProcess(42);
}
