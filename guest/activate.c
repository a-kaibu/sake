/*
 * 前面にいるアプリの見える最上位のウィンドウの重なりの順と活性とフォーカスを、SetWindowPos・BringWindowToTop・SetActiveWindow・
 * SetFocus で替える縦断シナリオ (user32)。
 *
 * a は枠の無いポップアップ、b は重なるウィンドウ、c は b が持つポップアップ、h は重なるウィンドウ。一手ごとに、受けたメッセージ
 * (WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は後ろの窓と旗も)、答えと最後のエラー、活性とフォーカスのウィンドウ、
 * GetTopWindow(NULL) から辿った自分のウィンドウの順 (見えるものに * を付ける) を書く。自分のウィンドウでないウィンドウは ? と書く。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI BringWindowToTop(HWND hwnd);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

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
static const char *NAMES[SLOTS] = {"a", "b", "c", "h"};
static BOOL watching;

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
    put("?");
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
        if (msg == WM_SHOWWINDOW) {
            put("(");
            put_hex((DWORD)wparam);
            put(",");
            put_hex((DWORD)lparam);
            put(")");
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void state(void) {
    HWND at;
    int left = 512;
    put(" | top=");
    for (at = GetTopWindow(NULL); at != NULL && left > 0; at = GetWindow(at, GW_HWNDNEXT), left--) {
        if (mine(at)) {
            name(at);
            put(IsWindowVisible(at) ? "*" : "");
        }
    }
    put(" active=");
    name(GetActiveWindow());
    put(" focus=");
    name(GetFocus());
    put("\r\n");
}

static void begin_call(const char *what, int at) {
    put(what);
    put(" ");
    name(windows[at]);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
}

static void end_call(BOOL ok) {
    watching = FALSE;
    put(ok ? " = 1 " : " = 0 ");
    put_hex(GetLastError());
    state();
}

/* 後ろの窓 `after` は、-1 が先頭 (NULL)、-2 が末尾、他はウィンドウの番号。 */
static void order(int at, int after, UINT flags) {
    HWND behind = after == -1 ? NULL : (after == -2 ? (HWND)1 : windows[after]);
    begin_call(after == -1 ? "top" : (after == -2 ? "bottom" : "behind"), at);
    put_hex(flags);
    end_call(SetWindowPos(windows[at], behind, 0, 0, 0, 0, flags));
}

static void activate(int at) {
    HWND previous;
    begin_call("activate", at);
    previous = SetActiveWindow(windows[at]);
    put(" was ");
    name(previous);
    end_call(TRUE);
}

static void focus(int at) {
    HWND previous;
    begin_call("focus", at);
    previous = SetFocus(windows[at]);
    put(" was ");
    name(previous);
    end_call(TRUE);
}

static void bring(int at) {
    begin_call("bring", at);
    end_call(BringWindowToTop(windows[at]));
}

static HWND make(DWORD style, HWND owner) {
    return CreateWindowExA(0, "Order", "o", style, 10, 10, 120, 90, owner, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    WNDCLASSA wc = {0};
    int i;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Order";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("activate: start\r\n");
    RegisterClassA(&wc);
    take_last_input();
    windows[3] = make(0x00CF0000u, NULL);
    ShowWindow(windows[3], 5);
    SetForegroundWindow(windows[3]);
    windows[0] = make(0x80000000u, NULL);
    windows[1] = make(0x00CF0000u, NULL);
    windows[2] = make(0x80000000u, windows[1]);
    for (i = 0; i < 3; i++) {
        ShowWindow(windows[i], 8);
    }
    put("made");
    state();
    /* 活性を替えない重なりの順。 */
    order(0, -1, 0x13);
    order(0, -2, 0x13);
    order(3, 0, 0x13);
    order(1, -1, 0x13);
    order(1, -2, 0x13);
    order(2, -1, 0x13);
    order(0, 2, 0x13);
    /* 活性を替える呼び出し。 */
    activate(0);
    activate(0);
    activate(1);
    activate(2);
    activate(3);
    focus(3);
    focus(0);
    focus(2);
    focus(1);
    bring(0);
    bring(0);
    bring(3);
    bring(2);
    bring(1);
    order(0, -1, 0x3);
    order(3, -1, 0x3);
    order(2, -1, 0x3);
    order(1, -2, 0x3);
    order(0, 3, 0x3);
    order(2, 0, 0x3);
    put("activate: end\r\n");
    ExitProcess(42);
}
