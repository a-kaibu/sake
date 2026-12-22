/*
 * 自分のプロセスが前面にいないときといるときに、隠れたウィンドウと活性でないウィンドウを SetWindowPos(HWND_TOP) で動かした後の、
 * スレッドの最上位のウィンドウの重なりの順の縦断シナリオ (user32 の SetWindowPos と EnumThreadWindows)。体験版 9ecf (吉里吉里2) は、
 * フォームを見せる前と後の両方で、隠れたフォームの枠を 0x33 で変える。
 *
 * 旗は 0x33 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED) と、SWP_NOOWNERZORDER を足した 0x233。前面にいるかは
 * GetForegroundWindow が自分のフォームかで書く。
 */
#include "out.h"
#include "user.h"

typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);

IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, WNDENUMPROC proc, LPARAM data);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT UINT WINAPI SendInput(UINT count, const DWORD *inputs, int size);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define WS_POPUP 0x80000000u
#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CA0000u
#define WS_EX_FORM 0x00010000u
/* SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED と、SWP_NOOWNERZORDER を足したもの。 */
#define SWP_REFRAME 0x33u
#define SWP_REFRAME_ALONE 0x233u
/* SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW。 */
#define SWP_SHOW_QUIET 0x57u
#define SLOTS 12

static HINSTANCE module;
static HWND windows[SLOTS];
static const char *names[SLOTS];

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_name(HWND hwnd) {
    char name[64];
    int i;
    for (i = 0; i < SLOTS; i++) {
        if (windows[i] != NULL && windows[i] == hwnd) {
            put(names[i]);
            return;
        }
    }
    put("(");
    if (GetClassNameA(hwnd, name, sizeof name) == 0) {
        name[0] = 0;
    }
    put(name);
    put(")");
}

/* 文字の入力の設定で在ったり無かったりする、入力方式のウィンドウか。 */
static BOOL depends_on_input(HWND hwnd) {
    static const char expected[] = "MSCTFIME UI";
    char name[64];
    int i;
    if (GetClassNameA(hwnd, name, sizeof name) != sizeof expected - 1) {
        return FALSE;
    }
    for (i = 0; i < (int)sizeof expected; i++) {
        if (name[i] != expected[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static BOOL CALLBACK visit(HWND hwnd, LPARAM data) {
    (void)data;
    if (!depends_on_input(hwnd)) {
        put(" ");
        put_name(hwnd);
    }
    return TRUE;
}

static void order(const char *name) {
    put(name);
    put(windows[0] != NULL && GetForegroundWindow() == windows[0] ? " F:" : " b:");
    EnumThreadWindows(GetCurrentThreadId(), visit, 0);
    put("\r\n");
}

static HWND make(int slot, const char *name, DWORD ex_style, DWORD style, int size, HWND owner) {
    names[slot] = name;
    windows[slot] = CreateWindowExA(ex_style, "SakeRaise", name, style, 40, 40, size, size, owner, NULL, module, NULL);
    return windows[slot];
}

static void drain(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static void reframe(const char *name, int slot, UINT flags) {
    SetWindowPos(windows[slot], NULL, 0, 0, 0, 0, flags);
    order(name);
}

/* 隠れた四つ (owned は owner を持ち主にする) と、見えるが活性でない一つを、`flags` で一つずつ動かす。 */
static void rounds(const char *title, UINT flags) {
    put("-- ");
    put(title);
    put(GetForegroundWindow() == windows[0] && windows[0] != NULL ? " foreground\r\n" : " background\r\n");
    order("before");
    reframe("low", 1, flags);
    reframe("middle", 2, flags);
    reframe("low.again", 1, flags);
    reframe("owner", 3, flags);
    reframe("owned", 4, flags);
    reframe("middle.again", 2, flags);
    reframe("still", 5, flags);
    reframe("low.last", 1, flags);
}

static void furnish(void) {
    make(1, "low", 0, WS_POPUP, 10, NULL);
    make(2, "middle", 0, WS_POPUP, 10, NULL);
    make(3, "owner", 0, WS_POPUP, 10, NULL);
    make(4, "owned", 0, WS_POPUP, 10, windows[3]);
    make(5, "still", 0, WS_APPLICATION, 0, NULL);
    SetWindowPos(windows[5], NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
}

/* F24 を押して放すキーボードの INPUT の二つの並び (type、キー、旗、時刻、付け足し、余り)。 */
static const DWORD keys[14] = {1, 0x87, 0, 0, 0, 0, 0, 1, 0x87, 2, 0, 0, 0, 0};

void entry(void) {
    WNDCLASSA wc = {0, window_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeRaise"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("raiseback: start\r\n");
    SetCursorPos(5, 5);
    GetSystemMetrics(0);
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    furnish();
    rounds("group", SWP_REFRAME);
    rounds("alone", SWP_REFRAME_ALONE);
    make(0, "form", WS_EX_FORM, WS_FORM, 300, NULL);
    order("form.made");
    ShowWindow(windows[0], 1);
    drain();
    order("form.shown");
    reframe("form.1", 0, SWP_REFRAME);
    reframe("low.1", 1, SWP_REFRAME);
    reframe("middle.1", 2, SWP_REFRAME);
    reframe("form.2", 0, SWP_REFRAME);
    reframe("owned.2", 4, SWP_REFRAME);
    reframe("form.alone.2", 0, SWP_REFRAME_ALONE);
    reframe("still.2", 5, SWP_REFRAME);
    reframe("low.2", 1, SWP_REFRAME);
    reframe("form.alone.3", 0, SWP_REFRAME_ALONE);
    reframe("still.alone.3", 5, SWP_REFRAME_ALONE);
    reframe("form.3", 0, SWP_REFRAME);
    make(7, "late", 0, WS_POPUP, 10, NULL);
    order("late.made");
    reframe("form.4", 0, SWP_REFRAME);
    reframe("late.4", 7, SWP_REFRAME);
    make(8, "last", 0, WS_POPUP, 10, NULL);
    order("last.made");
    SendInput(2, keys, 28);
    SetForegroundWindow(windows[0]);
    drain();
    Sleep(300);
    drain();
    order("front");
    reframe("middle.5", 2, SWP_REFRAME);
    reframe("form.5", 0, SWP_REFRAME);
    reframe("low.5", 1, SWP_REFRAME);
    reframe("owner.5", 3, SWP_REFRAME);
    reframe("form.alone.5", 0, SWP_REFRAME_ALONE);
    reframe("still.5", 5, SWP_REFRAME);
    reframe("low.6", 1, SWP_REFRAME);
    reframe("low.alone.6", 1, SWP_REFRAME_ALONE);
    reframe("form.6", 0, SWP_REFRAME);
    make(9, "newest", 0, WS_POPUP, 10, NULL);
    order("newest.made");
    reframe("late.6", 7, SWP_REFRAME);
    ShowWindow(windows[0], 0);
    drain();
    order("form.hidden");
    reframe("low.7", 1, SWP_REFRAME);
    reframe("form.7", 0, SWP_REFRAME);
    put("raiseback: end\r\n");
    ExitProcess(42);
}
