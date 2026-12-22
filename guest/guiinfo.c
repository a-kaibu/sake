/*
 * 見えるウィンドウの GetGUIThreadInfo・GetWindowInfo・GetLastActivePopup (user32)。
 * 活性・フォーカス・捕まえたマウス・カーソル (caret) の移り変わりごとに、スレッドの欄 (ハンドルは名前) と、活性の印のある GetWindowInfo の欄、
 * 持ち主と持たれるウィンドウの GetLastActivePopup を書く。木は guest/wintree.h の、top の子を無くしたもので、top を見せた後で left を作り直す。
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
    static const int extra[] = {LEFT, INNER, SECOND, RIGHT, VEILED, GLASS};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    for (i = 0; i < 6; i++) {
        DestroyWindow(tree[extra[i]]);
        tree[extra[i]] = NULL;
    }
    tree[GONE] = NULL;
    put("guiinfo: start\r\n");
    state("hidden");
    ShowWindow(tree[TOP], 5);
    state("top_shown");
    tree[LEFT] = planted(0, WS_CHILD | WS_VISIBLE, 10, 10, 60, 60, tree[TOP]);
    state("left_made");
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
    put("guiinfo: end\r\n");
    ExitProcess(42);
}
