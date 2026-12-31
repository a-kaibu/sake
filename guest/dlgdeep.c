/*
 * モーダルのダイアログの中から、そのダイアログを持ち主にもう一つのモーダルのダイアログを開くときに、三つのウィンドウへ送る
 * メッセージの順と、前後の並びを問うゲスト (user32)。Castle of the Winds のキャラクター作成は、この二段重ねで確認の箱を出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

/* キーボードの INPUT (i686 の 28 バイト)。 */
typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT UINT_PTR WINAPI SetTimer(HWND hwnd, UINT_PTR id, UINT elapse, TIMERPROC proc);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);

#define WM_INITDIALOG 0x0110u
#define WM_TIMER_ 0x0113u

/* 持ち主つきの DS_SETFONT・DS_MODALFRAME の箱 (WS_POPUP・WS_CAPTION・WS_SYSMENU) に、押しボタン一つ。 */
static __declspec(align(4)) WORD built[64];

/* 項目の前を 4 バイトの境界にそろえる。 */
static void build(void) {
    static const WORD head[] = {0x00c0, 0x80c8, 0, 0, 1, 10, 10, 120, 60, 0, 0, 'B', 'o', 'x', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0};
    static const WORD item[] = {0x0001, 0x5001, 0, 0, 40, 30, 40, 14, 1, 0xffff, 0x0080, 'O', 'K', 0, 0};
    int at = 0, i;
    for (i = 0; i < (int)(sizeof head / sizeof head[0]); i++) {
        built[at++] = head[i];
    }
    if (at & 1) {
        built[at++] = 0;
    }
    for (i = 0; i < (int)(sizeof item / sizeof item[0]); i++) {
        built[at++] = item[i];
    }
}

/* WM_GETICON は他のプロセス (シェル) も送り、実機の回ごとに数が変わるので書かない。 */
#define SKIPPED(msg) ((msg) == 0x007Fu)

/* 引数がハンドルのメッセージ (WM_SETFONT・WM_INITDIALOG・WM_CTLCOLOR*・WM_ENTERIDLE) は、値は実行ごとに変わるので、0 でないかと窓の名前を書く。 */
static int handles(UINT msg) {
    return msg == 0x0030u || msg == WM_INITDIALOG || msg == 0x0121u || msg == 0x0135u || msg == 0x0136u;
}

static void enter_window(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!handles(msg)) {
        enter(hwnd, msg, wparam, lparam);
        return;
    }
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    put_value(" handle", wparam != 0);
    put_window(" window", (HWND)lparam);
    put("\r\n");
    depth++;
}

static LRESULT CALLBACK owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    /* WM_ENTERIDLE は輪が待つたびに来て、回数は実行ごとに変わりうるので、初めの一つだけ書く。 */
    static int idled;
    if (unlogged(msg, lparam) || SKIPPED(msg) || (msg == 0x0121u && idled++)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter_window(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI KillTimer(HWND hwnd, UINT_PTR id);

#define GW_HWNDNEXT 2u

static HWND owner_window;
static HWND outer_window;

/* 三つのウィンドウの前から後ろへの並びを名前で書く。 */
static void put_order(HWND inner) {
    HWND at;
    put("order:");
    for (at = GetTopWindow(NULL); at != NULL; at = GetWindow(at, GW_HWNDNEXT)) {
        if (at == owner_window || at == outer_window || (inner != NULL && at == inner)) {
            put_window(" ", at);
        }
    }
    put("\r\n");
}

static void put_state(void) {
    put_window("active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" owner_enabled", (DWORD)IsWindowEnabled(owner_window));
    put_value(" outer_enabled", (DWORD)IsWindowEnabled(outer_window));
    put("\r\n");
}

static LRESULT CALLBACK inner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = FALSE;
    int logged;
    name_first(hwnd);
    logged = !unlogged(msg, lparam) && !SKIPPED(msg);
    if (logged) {
        enter_window(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_INITDIALOG) {
        SetTimer(hwnd, 1, 200, NULL);
        result = TRUE;
    }
    if (msg == WM_TIMER_) {
        KillTimer(hwnd, 1);
        put_order(hwnd);
        put_state();
        EndDialog(hwnd, 7);
        result = TRUE;
    }
    if (logged) {
        leave(hwnd, msg, lparam, result);
    }
    return result;
}

static LRESULT CALLBACK outer_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = FALSE;
    int logged;
    static int idled;
    name_first(hwnd);
    /* WM_ENTERIDLE は輪が待つたびに来て回数が実行ごとに変わりうるので、初めの一つだけ書く。 */
    logged = logging && !unlogged(msg, lparam) && !SKIPPED(msg) && !(msg == 0x0121u && idled++);
    if (logged) {
        enter_window(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_INITDIALOG) {
        outer_window = hwnd;
        SetTimer(hwnd, 1, 200, NULL);
        result = TRUE;
    }
    if (msg == WM_TIMER_) {
        LRESULT answer;
        KillTimer(hwnd, 1);
        drain();
        logging = 1;
        put("inner: open\r\n");
        name_next(2, "inner");
        answer = DialogBoxIndirectParamA(GetModuleHandleA(NULL), built, hwnd, inner_proc, 0);
        put_value("inner: result", (DWORD)answer);
        put("\r\n");
        put_order(NULL);
        put_state();
        drain();
        logging = 0;
        EndDialog(hwnd, 5);
        result = TRUE;
    }
    if (logged) {
        leave(hwnd, msg, lparam, result);
    }
    return result;
}

void entry(void) {
    static WNDCLASSA wc;
    LRESULT result;
    wc.proc = owner_proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDlgDeep";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    watched_by_others = 1;
    put("dlgdeep: start\r\n");
    build();
    RegisterClassA(&wc);
    take_last_input();
    name_next(0, "owner");
    owner_window = CreateWindowExA(0, "SakeDlgDeep", "owner", 0x00cf0000u, 100, 50, 300, 200, NULL, NULL, wc.instance, NULL);
    ShowWindow(owner_window, 5);
    SetForegroundWindow(owner_window);
    drain();
    name_next(1, "outer");
    result = DialogBoxIndirectParamA(wc.instance, built, owner_window, outer_proc, 0);
    put_value("result", (DWORD)result);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" enabled", (DWORD)IsWindowEnabled(owner_window));
    put("\r\n");
    put("dlgdeep: end\r\n");
    ExitProcess(42);
}
