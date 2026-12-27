/*
 * comctl32 の SetWindowSubclass・GetWindowSubclass・RemoveWindowSubclass・DefSubclassProc。手続きを呼ぶ順番と渡る値、手続きの中の
 * 追加と削除、手続きの外の DefSubclassProc、破棄の後の結果を出す。番地とハンドルは出さない。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef __INTPTR_TYPE__ LRESULT_;
typedef __UINTPTR_TYPE__ WPARAM_;
typedef __INTPTR_TYPE__ LPARAM_;
typedef LRESULT_(WINAPI *WNDPROC_)(HANDLE, unsigned int, WPARAM_, LPARAM_);
typedef LRESULT_(WINAPI *SUBCLASS_)(HANDLE, unsigned int, WPARAM_, LPARAM_, WPARAM_, WPARAM_);

typedef struct {
    unsigned int style;
    WNDPROC_ proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu_name;
    const char *class_name;
} CLASS_A;

IMPORT unsigned short WINAPI RegisterClassA(const CLASS_A *wc);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HANDLE parent, HANDLE menu, HANDLE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);
IMPORT LRESULT_ WINAPI DefWindowProcA(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l);
IMPORT LRESULT_ WINAPI SendMessageA(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l);
IMPORT BOOL WINAPI SetWindowSubclass(HANDLE window, SUBCLASS_ proc, WPARAM_ id, WPARAM_ data);
IMPORT BOOL WINAPI GetWindowSubclass(HANDLE window, SUBCLASS_ proc, WPARAM_ id, WPARAM_ *data);
IMPORT BOOL WINAPI RemoveWindowSubclass(HANDLE window, SUBCLASS_ proc, WPARAM_ id);
IMPORT LRESULT_ WINAPI DefSubclassProc(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l);

#define MARK 1234u
#define UNSET 0x5a5a5a5au
#define WM_USER_ 0x400u
#define WM_GETMINMAXINFO_ 0x24u
#define WM_NCDESTROY_ 0x82u

/* 手続きの中でする操作。WM_USER の wParam で選ぶ。 */
enum { NONE, REMOVE_SELF, ADD_SECOND, REMOVE_FIRST, SEND_INNER };

static LRESULT_ WINAPI first(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l, WPARAM_ id, WPARAM_ data);
static LRESULT_ WINAPI second(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l, WPARAM_ id, WPARAM_ data);

static void seen(const char *name, unsigned int message, WPARAM_ id, WPARAM_ data) {
    if (message >= WM_USER_ || message == WM_NCDESTROY_) {
        put(name);
        put("\r\n");
        line(" message", message);
        line(" id", (DWORD)id);
        line(" data", (DWORD)data);
    }
}

static LRESULT_ WINAPI first(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l, WPARAM_ id, WPARAM_ data) {
    seen("first", message, id, data);
    if (message == WM_USER_ && w == SEND_INNER) {
        line(" inner", (DWORD)SendMessageA(window, WM_USER_ + 1, 0, 0));
    }
    if (message == WM_USER_ && w == REMOVE_SELF) {
        line(" removed", (DWORD)RemoveWindowSubclass(window, first, id));
    }
    return DefSubclassProc(window, message, w, l) + 10;
}

static LRESULT_ WINAPI second(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l, WPARAM_ id, WPARAM_ data) {
    seen("second", message, id, data);
    if (message == WM_USER_ && w == ADD_SECOND) {
        line(" added", (DWORD)SetWindowSubclass(window, second, id + 1, data + 1));
    }
    if (message == WM_USER_ && w == REMOVE_FIRST) {
        line(" removed", (DWORD)RemoveWindowSubclass(window, first, 1));
    }
    if (message == WM_GETMINMAXINFO_) {
        /* 中身は POINT が五つ。三つ目の x は最大化した位置。 */
        LRESULT_ result = DefSubclassProc(window, message, w, l);
        ((int *)l)[4] = 321;
        return result;
    }
    return DefSubclassProc(window, message, w, l) + 1;
}

static LRESULT_ WINAPI proc(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l) {
    seen("proc", message, w, (WPARAM_)l);
    if (message >= WM_USER_) {
        return 100;
    }
    return DefWindowProcA(window, message, w, l);
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" result", value);
    line(" error", error);
    SetLastError(MARK);
}

static void get(const char *name, HANDLE window, SUBCLASS_ subclass, WPARAM_ id) {
    WPARAM_ data = UNSET;
    BOOL found = GetWindowSubclass(window, subclass, id, &data);
    result(name, (DWORD)found);
    line(" data", (DWORD)data);
}

static void send(const char *name, HANDLE window, WPARAM_ what) {
    result(name, (DWORD)SendMessageA(window, WM_USER_, what, 0));
}

#ifdef _WIN64
/* 64 ビットでは、番号と値と wParam と lParam が全部の幅で手続きに届く。0x402 を送る。 */
static LRESULT_ WINAPI whole(HANDLE window, unsigned int message, WPARAM_ w, LPARAM_ l, WPARAM_ id, WPARAM_ data) {
    if (message == WM_USER_ + 2) {
        line(" id.high", (DWORD)(id >> 32));
        line(" data.high", (DWORD)(data >> 32));
        line(" wparam.high", (DWORD)(w >> 32));
        line(" lparam.high", (DWORD)((WPARAM_)l >> 32));
    }
    return DefSubclassProc(window, message, w, l);
}

static void wide(HANDLE window) {
    WPARAM_ data = 0;
    result("set.wide", (DWORD)SetWindowSubclass(window, whole, 0x100000001ull, 0x200000002ull));
    result("get.wide", (DWORD)GetWindowSubclass(window, whole, 0x100000001ull, &data));
    line(" data", (DWORD)data);
    line(" data.high", (DWORD)(data >> 32));
    result("send.wide", (DWORD)SendMessageA(window, WM_USER_ + 2, 0x300000003ull, 0x400000004ll));
    result("remove.wide", (DWORD)RemoveWindowSubclass(window, whole, 0x100000001ull));
}
#endif

void entry(void) {
    static CLASS_A wc;
    int limits[10];
    HANDLE window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("subclass: start\r\n");
    wc.proc = proc;
    wc.class_name = "subclass";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "subclass", "s", 0, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
    SetLastError(MARK);
    result("outside.none", (DWORD)DefSubclassProc(window, WM_USER_, 1, 0));
    result("set.null.window", (DWORD)SetWindowSubclass(NULL, first, 1, 2));
    result("set.bogus", (DWORD)SetWindowSubclass((HANDLE)0x12345678, first, 1, 2));
    result("set.null.proc", (DWORD)SetWindowSubclass(window, NULL, 1, 2));
    get("get.none", window, first, 1);
    result("remove.none", (DWORD)RemoveWindowSubclass(window, first, 1));
    result("set.first", (DWORD)SetWindowSubclass(window, first, 1, 11));
    result("set.second", (DWORD)SetWindowSubclass(window, second, 2, 22));
    get("get.first", window, first, 1);
    get("get.other.id", window, first, 2);
    result("get.null", (DWORD)GetWindowSubclass(window, first, 1, NULL));
    send("send", window, NONE);
    result("outside", (DWORD)DefSubclassProc(window, WM_USER_, 1, 0));
    result("set.again", (DWORD)SetWindowSubclass(window, first, 1, 12));
    send("send.updated", window, NONE);
    send("send.nested", window, SEND_INNER);
    send("send.add", window, ADD_SECOND);
    send("send.added", window, NONE);
    result("remove.added", (DWORD)RemoveWindowSubclass(window, second, 3));
    send("send.remove.first", window, REMOVE_FIRST);
    send("send.without.first", window, NONE);
    result("set.first.again", (DWORD)SetWindowSubclass(window, first, 1, 13));
    send("send.remove.self", window, REMOVE_SELF);
    send("send.after", window, NONE);
    for (int i = 0; i < 10; i++) {
        limits[i] = 0;
    }
    result("minmax", (DWORD)SendMessageA(window, WM_GETMINMAXINFO_, 0, (LPARAM_)limits));
    line(" x", (DWORD)limits[4]);
    result("remove.second", (DWORD)RemoveWindowSubclass(window, second, 2));
    send("send.bare", window, NONE);
#ifdef _WIN64
    wide(window);
#endif
    result("set.first.last", (DWORD)SetWindowSubclass(window, first, 1, 14));
    result("destroy", (DWORD)DestroyWindow(window));
    get("get.destroyed", window, first, 1);
    result("remove.destroyed", (DWORD)RemoveWindowSubclass(window, first, 1));
    put("subclass: end\r\n");
    ExitProcess(42);
}
