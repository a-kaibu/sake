/*
 * 隠れた最上位のウィンドウの重なりの順を、SetWindowPos (位置と大きさを替えない形) と BringWindowToTop で替える縦断シナリオ (user32)。
 *
 * 一手ごとに、受けたメッセージ (WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は後ろの窓と旗も)、答えと最後のエラー、
 * 活性とフォーカスのウィンドウ、GetTopWindow(NULL) から辿った自分のウィンドウの順を書く。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI BringWindowToTop(HWND hwnd);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define MARK 1234u
#define GW_HWNDFIRST 0u
#define GW_HWNDLAST 1u
#define GW_HWNDNEXT 2u
#define GW_HWNDPREV 3u
#define HWND_BOTTOM_ ((HWND)1)
#define SLOTS 4

typedef struct {
    HWND hwnd, after;
    int x, y, cx, cy;
    UINT flags;
} POSITIONED;

static HWND windows[SLOTS];
static const char *NAMES[SLOTS] = {"a", "b", "c", "d"};
static BOOL watching;

IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);

/* このスレッドの既定の IME のウィンドウか。重なりの順の中の位置を見るために書く。 */
static BOOL ime(HWND hwnd) {
    char class_name[8];
    if (GetWindowThreadProcessId(hwnd, NULL) != GetCurrentThreadId()) {
        return FALSE;
    }
    return GetClassNameA(hwnd, class_name, sizeof class_name) == 3 && class_name[0] == 'I' && class_name[1] == 'M' && class_name[2] == 'E';
}

static void name(HWND hwnd) {
    int i;
    if (hwnd == NULL) {
        put("-");
        return;
    }
    if (hwnd == HWND_BOTTOM_) {
        put("bottom");
        return;
    }
    for (i = 0; i < SLOTS; i++) {
        if (windows[i] == hwnd) {
            put(NAMES[i]);
            return;
        }
    }
    put(ime(hwnd) ? "i" : "?");
}

static BOOL mine(HWND hwnd) {
    int i;
    for (i = 0; i < SLOTS; i++) {
        if (windows[i] == hwnd) {
            return TRUE;
        }
    }
    return FALSE;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* WM_GETICON はタスクバーが別のプロセスから尋ねるもので、呼び出しの答えではないので書かない。 */
    if (watching && msg != 0x7Fu) {
        put(" ");
        name(hwnd);
        put(":");
        put_hex(msg);
        if (msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
            const POSITIONED *pos = (const POSITIONED *)lparam;
            put("(");
            name(pos->after);
            put(",");
            put_hex(pos->flags);
            put(")");
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 自分のウィンドウを `first` から `cmd` の向きに辿った順。 */
static void walk(HWND first, UINT cmd) {
    HWND at;
    int left = 512;
    for (at = first; at != NULL && left > 0; at = GetWindow(at, cmd), left--) {
        if (mine(at) || ime(at)) {
            name(at);
        }
    }
}

static void state(void) {
    put(" | top=");
    walk(GetTopWindow(NULL), GW_HWNDNEXT);
    put(" active=");
    name(GetActiveWindow());
    put(" focus=");
    name(GetFocus());
    put("\r\n");
}

static void order(const char *what, int at, HWND after, UINT flags) {
    BOOL got;
    put(what);
    put(" ");
    name(windows[at]);
    put(" after ");
    name(after);
    put(" ");
    put_hex(flags);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
    got = SetWindowPos(windows[at], after, 0, 0, 0, 0, flags);
    watching = FALSE;
    put(got ? " = 1 " : " = 0 ");
    put_hex(GetLastError());
    state();
}

static void bring(const char *what, int at) {
    BOOL got;
    put(what);
    put(" ");
    name(windows[at]);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
    got = BringWindowToTop(windows[at]);
    watching = FALSE;
    put(got ? " = 1 " : " = 0 ");
    put_hex(GetLastError());
    state();
}

static HWND make(DWORD style, HWND owner) {
    return CreateWindowExA(0, "Order", "o", style, 10, 10, 120, 90, owner, NULL, GetModuleHandleA(NULL), NULL);
}

static void each(UINT flags) {
    order("top", 0, NULL, flags);
    order("top again", 0, NULL, flags);
    order("bottom", 0, HWND_BOTTOM_, flags);
    order("bottom again", 0, HWND_BOTTOM_, flags);
    order("behind", 1, windows[2], flags);
    order("behind again", 1, windows[2], flags);
    order("self", 1, windows[1], flags);
    order("top", 2, NULL, flags);
}

void entry(void) {
    WNDCLASSA wc = {0};
    int i;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Order";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("zorder: start\r\n");
    RegisterClassA(&wc);
    take_last_input();
    for (i = 0; i < 3; i++) {
        windows[i] = make(0x00CF0000u, NULL);
    }
    put("made");
    state();
    put("first ");
    walk(GetWindow(windows[0], GW_HWNDFIRST), GW_HWNDNEXT);
    put(" last ");
    walk(GetWindow(windows[0], GW_HWNDLAST), GW_HWNDPREV);
    put(" prev of a ");
    walk(GetWindow(windows[0], GW_HWNDPREV), GW_HWNDPREV);
    put("\r\n");
    /* SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE */
    each(0x13);
    bring("bring", 0);
    bring("bring again", 0);
    bring("bring", 1);
    /* SWP_NOSIZE | SWP_NOMOVE */
    each(0x3);
    windows[3] = make(0x80000000u, windows[1]);
    put("owned d of b");
    state();
    order("bottom owner", 1, HWND_BOTTOM_, 0x13);
    order("top owner", 1, NULL, 0x13);
    order("bottom owned", 3, HWND_BOTTOM_, 0x13);
    order("top owned", 3, NULL, 0x13);
    order("behind owned", 0, windows[3], 0x13);
    bring("bring owner", 1);
    bring("bring owned", 3);
    order("behind the gone", 0, (HWND)windows[2], 0x13);
    DestroyWindow(windows[2]);
    order("behind a gone window", 0, windows[2], 0x13);
    put("zorder: end\r\n");
    ExitProcess(42);
}
