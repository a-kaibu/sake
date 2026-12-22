/*
 * 隠れた親の中の、ゲストのクラスの子の中に子を作る縦断シナリオ。体験版 206195984562 (WinRAR の自己解凍書庫) が置く
 * HTML の部品は、隠れた子の中に大きさ 0 の WS_VISIBLE の子を作り、大きさを変えて、フォーカスを当て、その中にまた子を作る。
 *
 * 親・子・孫・曾孫の手続きに届くメッセージを全て書く (guest/winlog.h)。孫と曾孫を作る・動かす・子を動かして孫を運ぶ・
 * 孫へフォーカスを当てる・子を見せて隠す・フォーカスのある子を壊す・フォーカスのある孫を持つ子を隠して、また壊す、の順に問う。
 *
 * 親を活性にする所は、他のプロセスのウィンドウとの重なりの順で届くメッセージが変わるので書かない (guest/childmove.c が問う)。
 * フォーカスのあるウィンドウを隠す間の最後のエラーは、同じ機械でも実行のたびに変わるので書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int cmd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

#define SW_HIDE 0
#define SW_SHOW 5
#define INNER 0x56010000u

static HINSTANCE module;
static HWND family[4];
static const char *const NAMES[4] = {"parent", "child", "inner", "deep"};

static void all(void) {
    int i;
    for (i = 0; i < 4; i++) {
        if (IsWindow(family[i])) {
            put_family(NAMES[i], family[i]);
        }
    }
    put_window("focus", GetFocus());
    put("\r\n");
}

/* 列を空にする。その間に他のプロセスが題名を問い合わせることがある。 */
static void drained(void) {
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
}

static void create(int slot, DWORD style, int x, int y, int cx, int cy) {
    name_next(slot, NAMES[slot]);
    call_begin(NAMES[slot]);
    family[slot] = CreateWindowExA(0, "SakeNest", NULL, style, x, y, cx, cy, family[slot - 1], NULL, module, NULL);
    call_end(NAMES[slot], family[slot] != NULL);
    all();
}

static void move(const char *call, HWND hwnd, int x, int y, int cx, int cy) {
    call_begin(call);
    call_end(call, (DWORD)MoveWindow(hwnd, x, y, cx, cy, TRUE));
    all();
}

static void show(const char *call, HWND hwnd, int command) {
    watched_by_others = command == SW_HIDE;
    call_begin(call);
    call_end(call, (DWORD)ShowWindow(hwnd, command));
    watched_by_others = 0;
    all();
}

static void focus(const char *call, HWND hwnd) {
    HWND before;
    call_begin(call);
    before = SetFocus(hwnd);
    call_end(call, before != NULL);
    all();
}

static void destroy(const char *call, HWND hwnd) {
    call_begin(call);
    call_end(call, (DWORD)DestroyWindow(hwnd));
    all();
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childnest: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeNest";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    family[0] = CreateWindowExA(0, "SakeNest", "SakeNest", 0x80C00000u, 100, 60, 640, 480, NULL, NULL, module, NULL);
    watch(0, family[0], NAMES[0]);
    drain();
    logging = 1;
    create(1, 0x40000000u, 10, 20, 200, 100);
    create(2, INNER, 0, 0, 0, 0);
    move("inner.grown", family[2], 0, 0, 200, 100);
    logging = 0;
    SetFocus(family[0]);
    drain();
    logging = 1;
    focus("focus.inner", family[2]);
    focus("focus.again", family[2]);
    create(3, INNER, 5, 6, 150, 70);
    move("child.moved", family[1], 30, 5, 200, 100);
    move("inner.smaller", family[2], 1, 2, 90, 80);
    move("deep.moved", family[3], 7, 8, 40, 30);
    drained();
    show("child.shown", family[1], SW_SHOW);
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(family[1]));
    show("inner.hidden", family[2], SW_HIDE);
    show("inner.shown", family[2], SW_SHOW);
    destroy("destroy.deep", family[3]);
    create(3, 0x56000000u, 0, 0, 90, 80);
    drained();
    destroy("destroy.child", family[1]);
    create(1, 0x40000000u, 10, 20, 200, 100);
    create(2, INNER, 0, 0, 200, 100);
    create(3, INNER, 0, 0, 200, 100);
    focus("focus.grandchild", family[2]);
    show("child.shown.focused", family[1], SW_SHOW);
    show("child.hidden.focused", family[1], SW_HIDE);
    show("child.shown.again", family[1], SW_SHOW);
    focus("focus.grandchild.again", family[2]);
    destroy("destroy.child.focused", family[1]);
    drained();
    destroy("destroy.parent", family[0]);
    put("childnest: end\r\n");
    ExitProcess(42);
}
