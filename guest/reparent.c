/*
 * 前面にいるアプリで、子のウィンドウの親を SetParent で付け替える縦断シナリオ (user32)。
 *
 * a は枠の無いポップアップ、b は重なるウィンドウ、k は a の子、j は b の子、h は前面の重なるウィンドウ。子の k と j を、ゲストのウィンドウの
 * 間で付け替える。子の並びは GW_CHILD から辿って書く。隠れた組み合わせと見える組み合わせで
 * 付け替え、受けたメッセージ (WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は後ろの窓と旗と位置も)、返り値と最後のエラー、
 * 各ウィンドウの親 (GetAncestor の GA_PARENT) と見え方と矩形、活性とフォーカス、最上位の重なり順を書く。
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
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);

#define MARK 1234u
#define GW_HWNDFIRST 0u
#define GW_HWNDLAST 1u
#define GW_HWNDNEXT 2u
#define GW_CHILD 5u
#define GW_HWNDPREV 3u
#define HWND_BOTTOM_ ((HWND)1)
#define SLOTS 5

typedef struct {
    HWND hwnd, after;
    int x, y, cx, cy;
    UINT flags;
} POSITIONED;

static HWND windows[SLOTS];
static const char *NAMES[SLOTS] = {"a", "b", "k", "h", "j"};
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
            put(",");
            put_hex((DWORD)pos->x);
            put(",");
            put_hex((DWORD)pos->y);
            put(",");
            put_hex((DWORD)pos->cx);
            put(",");
            put_hex((DWORD)pos->cy);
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

static void families(void) {
    int i;
    for (i = 0; i < 3; i++) {
        RECT r;
        put("  ");
        put(NAMES[i]);
        put(" in=");
        name(GetAncestor(windows[i], 1));
        put(IsWindowVisible(windows[i]) ? "v " : "h ");
        GetWindowRect(windows[i], &r);
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
    }
    for (i = 0; i < 2; i++) {
        HWND at;
        int left = 16;
        put("  ");
        put(NAMES[i]);
        put(":");
        for (at = GetWindow(windows[i], GW_CHILD); at != NULL && left > 0; at = GetWindow(at, GW_HWNDNEXT), left--) {
            name(at);
        }
    }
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

/* `parent` が -1 なら NULL (デスクトップ)。 */
static void parent_to(int at, int parent) {
    HWND to = parent == -1 ? NULL : windows[parent];
    HWND previous;
    begin_call("parent", at);
    previous = SetParent(windows[at], to);
    watching = FALSE;
    put(" to ");
    name(to);
    put(" was ");
    name(previous);
    end_call(previous != NULL);
    families();
}

static HWND make(DWORD style, HWND parent, int x, int y) {
    return CreateWindowExA(0, "Order", "o", style, x, y, 120, 90, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void round_of_moves(void) {
    parent_to(2, 1);
    parent_to(2, 1);
    parent_to(2, 0);
    parent_to(2, 1);
    parent_to(4, 0);
    parent_to(4, 1);
    parent_to(2, 2);
    parent_to(2, 0);
}

void entry(void) {
    WNDCLASSA wc = {0};
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Order";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("reparent: start\r\n");
    RegisterClassA(&wc);
    take_last_input();
    windows[3] = make(0x00CF0000u, NULL, 200, 200);
    ShowWindow(windows[3], 5);
    SetForegroundWindow(windows[3]);
    windows[0] = make(0x80000000u, NULL, 10, 20);
    windows[1] = make(0x00CF0000u, NULL, 300, 40);
    windows[2] = make(0x40000000u, windows[0], 5, 7);
    windows[4] = make(0x40000000u, windows[1], 9, 11);
    put("hidden");
    state();
    families();
    round_of_moves();
    /* 見える組は、子の無い親を見せてから子を作る。 */
    DestroyWindow(windows[0]);
    DestroyWindow(windows[1]);
    windows[0] = make(0x80000000u, NULL, 10, 20);
    windows[1] = make(0x00CF0000u, NULL, 300, 40);
    ShowWindow(windows[0], 8);
    ShowWindow(windows[1], 8);
    windows[2] = make(0x40000000u, windows[0], 5, 7);
    ShowWindow(windows[2], 5);
    windows[4] = make(0x40000000u, windows[1], 9, 11);
    put("shown");
    state();
    families();
    round_of_moves();
    put("reparent: end\r\n");
    ExitProcess(42);
}
