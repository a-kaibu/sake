/*
 * ウィンドウを壊す間に届くメッセージの手続きが、ウィンドウを壊す・作る・並べ替えるときの順。
 *
 * 親の無い t の子に a・b・e、a の子に c・d・f がある、隠れた木を毎回作る。t・a・c のどれかを DestroyWindow で壊し、どれかのウィンドウの
 * 手続きが、WM_UAHDESTROYWINDOW・子を壊す WM_PARENTNOTIFY・WM_DESTROY・WM_NCDESTROY のどれかを受けたときに一度だけ、どれかの
 * ウィンドウを壊すか、その下に子 (n) を作るか、兄弟の一番下へ下げる。届くメッセージのある全ての組を一行ずつ書く。
 *
 * 一行は `壊すもの/受けるもの とメッセージ/すること: 届いたメッセージ = 答え`。届いたメッセージは受けたウィンドウの名前と、
 * u (WM_UAHDESTROYWINDOW)・d (WM_DESTROY)・z (WM_NCDESTROY)・m (WM_NCCREATE)・k (WM_CREATE)・子を壊す知らせの -名前・子を作った知らせの +名前 で書き、
 * 手続きのしたことはかっこで囲んで答えを後ろに書く。答えの FALSE か NULL には最後のエラーをつける。行の終わりの left は、壊し終えた後に残ったウィンドウ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WM_UAHDESTROYWINDOW 0x0090u
#define WM_NCCREATE 0x0081u
#define WM_PARENTNOTIFY 0x0210u
#define T 0
#define A 1
#define B 2
#define C 3
#define D 4
#define E 5
#define F 6
#define MADE 7
#define COUNT 8
#define MARKED 6
#define HEARD 4

#define ACT_DESTROY 0
#define ACT_CREATE 1
#define ACT_LOWER 2

static const char *const NAMES[COUNT] = {"t", "a", "b", "c", "d", "e", "f", "n"};
static const char *const ACTS[3] = {"destroy", "create", "lower"};
/* 書くメッセージ。はじめの HEARD 個は、手続きが何かをするきっかけにもなる。 */
static const UINT MESSAGES[MARKED] = {WM_UAHDESTROYWINDOW, WM_PARENTNOTIFY, WM_DESTROY, WM_NCDESTROY, WM_NCCREATE, WM_CREATE};
static const char *const MARKS[MARKED] = {"u", "p", "d", "z", "m", "k"};
static const int ROOTS[3] = {T, A, C};

static HINSTANCE module;
static HWND tree[COUNT];
static int logging;
/* 手続きがまだしていない一度のこと。 */
static int armed;
static int hearer;
static UINT heard;
static int act;
static int target;
/* 手続きが子を作っている間は 1。最初にメッセージを受けた、名前の無いウィンドウが n になる。 */
static int making;

static int slot_of(HWND hwnd) {
    int i;
    for (i = 0; i < COUNT; i++) {
        if (tree[i] != NULL && tree[i] == hwnd) {
            return i;
        }
    }
    return -1;
}

static void put_slot(HWND hwnd) {
    int slot = slot_of(hwnd);
    put(slot < 0 ? "?" : NAMES[slot]);
}

static HWND make(HWND parent) {
    return CreateWindowExA(0, "SakeDestroyNest", NULL, parent == NULL ? 0x80C00000u : 0x40000000u, 10, 20, 100, 80, parent, NULL, module, NULL);
}

/* 答え。0 には最後のエラーをつける。 */
static void put_answer(int ok) {
    if (ok) {
        put("1");
    } else {
        DWORD error = GetLastError();
        put("0:");
        put_hex(error);
    }
}

static void perform(void) {
    HWND hwnd = tree[target];
    put(" (");
    SetLastError(0);
    if (act == ACT_DESTROY) {
        BOOL done = DestroyWindow(hwnd);
        put(")");
        put_answer(done != 0);
    } else if (act == ACT_CREATE) {
        HWND made;
        making = 1;
        made = make(hwnd);
        making = 0;
        put(")");
        put_answer(made != NULL);
    } else {
        BOOL done = SetWindowPos(hwnd, (HWND)1, 0, 0, 0, 0, 0x0013u);
        put(")");
        put_answer(done != 0);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int i;
    if (making && tree[MADE] == NULL && slot_of(hwnd) < 0) {
        tree[MADE] = hwnd;
    }
    for (i = 0; i < MARKED; i++) {
        if (logging && msg == MESSAGES[i]) {
            put(" ");
            put_slot(hwnd);
            if (msg == WM_PARENTNOTIFY) {
                put((wparam & 0xFFFFu) == WM_DESTROY ? "-" : "+");
                put_slot((HWND)lparam);
            } else {
                put(MARKS[i]);
            }
            if (armed && heard == msg && slot_of(hwnd) == hearer) {
                armed = 0;
                perform();
            }
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void scenario(int root, int message) {
    BOOL done;
    int i;
    tree[T] = make(NULL);
    tree[A] = make(tree[T]);
    tree[B] = make(tree[T]);
    tree[C] = make(tree[A]);
    tree[D] = make(tree[A]);
    tree[E] = make(tree[T]);
    tree[F] = make(tree[A]);
    tree[MADE] = NULL;
    heard = MESSAGES[message];
    put(NAMES[root]);
    if (armed) {
        put("/");
        put(NAMES[hearer]);
        put(MARKS[message]);
        put("/");
        put(ACTS[act]);
        put(" ");
        put(NAMES[target]);
    }
    put(":");
    logging = 1;
    SetLastError(0);
    done = DestroyWindow(tree[root]);
    put(" = ");
    put_answer(done != 0);
    logging = 0;
    put(" left");
    for (i = 0; i < COUNT; i++) {
        if (tree[i] != NULL && IsWindow(tree[i])) {
            put(" ");
            put(NAMES[i]);
        }
    }
    put("\r\n");
    armed = 0;
    for (i = 0; i < COUNT; i++) {
        if (tree[i] != NULL && IsWindow(tree[i])) {
            DestroyWindow(tree[i]);
        }
        tree[i] = NULL;
    }
}

/* `slot` は `root` か、その子孫か。 */
static int within(int root, int slot) {
    return root == slot || root == T || (root == A && (slot == C || slot == D || slot == F));
}

/* `root` を壊す間に、`slot` へ `message` 番目のメッセージが届くか。 */
static int arrives(int root, int message, int slot) {
    if (MESSAGES[message] == WM_UAHDESTROYWINDOW) {
        return slot == root;
    }
    if (MESSAGES[message] == WM_PARENTNOTIFY) {
        return (root == A && slot == T) || (root == C && slot == A);
    }
    return within(root, slot);
}

void entry(void) {
    WNDCLASSA wc;
    int root;
    int message;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("destroynest: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDestroyNest";
    RegisterClassA(&wc);
    for (root = 0; root < 3; root++) {
        scenario(ROOTS[root], 0);
        for (message = 0; message < HEARD; message++) {
            for (hearer = T; hearer <= F; hearer++) {
                if (!arrives(ROOTS[root], message, hearer)) {
                    continue;
                }
                for (act = ACT_DESTROY; act <= ACT_LOWER; act++) {
                    /* t には兄弟が無いので、下げない。 */
                    for (target = act == ACT_LOWER ? A : T; target <= F; target++) {
                        armed = 1;
                        scenario(ROOTS[root], message);
                    }
                }
            }
        }
    }
    put("destroynest: end\r\n");
    ExitProcess(42);
}
