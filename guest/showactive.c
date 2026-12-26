/*
 * 最上位のウィンドウの表示と非表示を、ShowWindow の SW_HIDE (0)・SW_SHOWNOACTIVATE (4)・SW_SHOW (5)・SW_SHOWNA (8) で替える (活性の移る形を含む)
 * 縦断シナリオ (user32)。
 *
 * a は枠の無いポップアップ、b は重なるウィンドウ、c は b が持つポップアップ。h は前面を持つための重なるウィンドウ。一手ごとに、
 * 受けたメッセージ (WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は後ろの窓と旗も、WM_SHOWWINDOW は二つの引数も)、答えと
 * 最後のエラー、活性とフォーカスのウィンドウ、GetTopWindow(NULL) から辿った自分のウィンドウの順 (見えるものに * を付ける) を書く。
 * 自分のウィンドウでないウィンドウは ? と書く。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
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

static void show(int at, int command) {
    BOOL was;
    put("show ");
    name(windows[at]);
    put(" ");
    put_hex((DWORD)command);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
    was = ShowWindow(windows[at], command);
    watching = FALSE;
    put(was ? " = 1 " : " = 0 ");
    put_hex(GetLastError());
    state();
}

static HWND make(DWORD style, HWND owner) {
    return CreateWindowExA(0, "Order", "o", style, 10, 10, 120, 90, owner, NULL, GetModuleHandleA(NULL), NULL);
}

/* 隠れた `at` を各指定で見せて隠し、見えるものへ同じ指定をもう一度当てる。 */
static void cycle(int at) {
    static const int COMMANDS[] = {4, 8, 5};
    int i;
    for (i = 0; i < 3; i++) {
        show(at, COMMANDS[i]);
        show(at, COMMANDS[i]);
        show(at, 0);
        show(at, 0);
    }
}

void entry(void) {
    WNDCLASSA wc = {0};
    int i, j;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Order";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showactive: start\r\n");
    RegisterClassA(&wc);
    take_last_input();
    windows[3] = make(0x00CF0000u, NULL);
    ShowWindow(windows[3], 5);
    SetForegroundWindow(windows[3]);
    windows[0] = make(0x80000000u, NULL);
    windows[1] = make(0x00CF0000u, NULL);
    windows[2] = make(0x80000000u, windows[1]);
    put("made");
    state();
    for (i = 0; i < 3; i++) {
        cycle(i);
    }
    /* 他の自分のウィンドウが見えるときに、見せる指定と隠す順を替える。 */
    for (j = 4; j <= 8; j += 4) {
        show(0, 5);
        show(1, j);
        show(2, j);
        show(0, 0);
        show(1, 0);
        show(2, 0);
    }
    show(1, 5);
    show(2, 5);
    show(0, 5);
    show(0, 8);
    show(1, 0);
    show(1, 4);
    show(2, 0);
    show(0, 0);
    show(3, 0);
    show(3, 5);
    put("showactive: end\r\n");
    ExitProcess(42);
}
