/*
 * 見えるウィンドウの GetGUIThreadInfo・GetWindowInfo・GetLastActivePopup (user32)。
 * 活性・フォーカス・捕まえたマウス・カーソル (caret) の移り変わりごとに、スレッドの欄 (ハンドルは名前) と、活性の印のある GetWindowInfo の欄、
 * 持ち主と持たれるウィンドウの GetLastActivePopup を書く。木は guest/wintree.h の、top の子を left だけにしたもの。
 */
#include "wintree.h"

IMPORT BOOL WINAPI GetGUIThreadInfo(DWORD thread, DWORD *info);
IMPORT BOOL WINAPI GetWindowInfo(HWND hwnd, DWORD *info);
IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);
IMPORT BOOL WINAPI CreateCaret(HWND hwnd, HANDLE bitmap, int cx, int cy);
IMPORT BOOL WINAPI SetCaretPos(int x, int y);
IMPORT BOOL WINAPI DestroyCaret(void);

static void state(const char *name) {
    static const int asked[] = {TOP, LEFT, POPUP, NESTED, FRAMED, LONE};
    DWORD fields[15];
    BOOL got;
    int i;
    put(name);
    fields[0] = 48;
    SetLastError(MARK);
    got = GetGUIThreadInfo(GetCurrentThreadId(), fields);
    put(" got=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" flags=");
    put_hex(fields[1]);
    for (i = 2; i < 8; i++) {
        put(" ");
        put(named((HWND)fields[i]));
    }
    for (i = 8; i < 12; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put("\r\n");
    for (i = 0; i < 6; i++) {
        HWND hwnd = tree[asked[i]];
        if (hwnd == NULL) {
            continue;
        }
        put("  ");
        put(names[asked[i]]);
        put(" last=");
        put(named(GetLastActivePopup(hwnd)));
        fields[0] = 60;
        GetWindowInfo(hwnd, fields);
        put(" style=");
        put_hex(fields[9]);
        put(" ex=");
        put_hex(fields[10]);
        put(" status=");
        put_hex(fields[11]);
        put("\r\n");
    }
}

void entry(void) {
    static const int extra[] = {INNER, SECOND, RIGHT, VEILED, GLASS};
    int i;
    plant();
    for (i = 0; i < 5; i++) {
        DestroyWindow(tree[extra[i]]);
        tree[extra[i]] = NULL;
    }
    tree[GONE] = NULL;
    put("guiinfo: start\r\n");
    state("hidden");
    ShowWindow(tree[TOP], 5);
    state("top_shown");
    SetFocus(tree[LEFT]);
    state("left_focus");
    SetCapture(tree[TOP]);
    state("top_capture");
    ReleaseCapture();
    CreateCaret(tree[LEFT], NULL, 3, 12);
    state("caret_made");
    SetCaretPos(7, 9);
    state("caret_placed");
    CreateCaret(tree[TOP], NULL, 0, 0);
    state("caret_again");
    DestroyCaret();
    state("caret_gone");
    ShowWindow(tree[POPUP], 5);
    state("popup_shown");
    ShowWindow(tree[NESTED], 5);
    state("nested_shown");
    ShowWindow(tree[TOP], 5);
    state("top_again");
    SetFocus(tree[TOP]);
    state("top_focus");
    SetFocus(tree[NESTED]);
    state("nested_focus");
    ShowWindow(tree[NESTED], 0);
    state("nested_hidden");
    DestroyWindow(tree[NESTED]);
    tree[NESTED] = NULL;
    state("nested_gone");
    ShowWindow(tree[LONE], 5);
    state("lone_shown");
    ShowWindow(tree[FRAMED], 5);
    state("framed_shown");
    put("guiinfo: end\r\n");
    ExitProcess(42);
}
