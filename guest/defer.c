/*
 * BeginDeferWindowPos・DeferWindowPos・EndDeferWindowPos の答えと最後のエラーと、子の窓に届くメッセージの順。
 * 子は隠れた親の中に置く。
 */
#include "out.h"
#include "user.h"

#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define MOVE 0x0014u /* SWP_NOZORDER | SWP_NOACTIVATE */

IMPORT HANDLE WINAPI BeginDeferWindowPos(int count);
IMPORT HANDLE WINAPI DeferWindowPos(HANDLE batch, HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI EndDeferWindowPos(HANDLE batch);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);

static HWND top, other_top, a, b, stray;
static int listening;

static void rect_of(const char *name, HWND hwnd) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    put(name);
    put_hex((DWORD)rect.left);
    put(",");
    put_hex((DWORD)rect.right);
}

static const char *named(HWND hwnd) {
    return hwnd == NULL ? "null" : hwnd == a ? "a" : hwnd == b ? "b" : hwnd == stray ? "stray" : "other";
}

static void number(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static LRESULT WINAPI child_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (listening) {
        put("  ");
        put(named(hwnd));
        number(" message=", msg);
        number(" wparam=", (DWORD)wparam);
        if (msg == 0x0046 || msg == 0x0047) {
            const DWORD *pos = (const DWORD *)lparam;
            number(" after=", pos[1]);
            number(" x=", pos[2]);
            number(" y=", pos[3]);
            number(" cx=", pos[4]);
            number(" cy=", pos[5]);
            number(" flags=", pos[6]);
        }
        if (msg == 0x0003 || msg == 0x0005) {
            number(" lparam=", (DWORD)lparam);
        }
        if (msg == 0x0046 || msg == 0x0083 || msg == 0x0047) {
            rect_of(" a at=", a);
            rect_of(" b at=", b);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void said(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    number("=", got);
    number(" error=", error);
    put("\r\n");
}

static HANDLE begun(int count) {
    HANDLE batch;
    SetLastError(1234);
    batch = BeginDeferWindowPos(count);
    said("begin", batch != NULL);
    return batch;
}

static HANDLE deferred(HANDLE batch, HWND hwnd, int x, int y, int cx, int cy, UINT flags) {
    HANDLE next;
    SetLastError(1234);
    next = DeferWindowPos(batch, hwnd, NULL, x, y, cx, cy, flags);
    said(next == NULL ? "defer null" : next == batch ? "defer same" : "defer moved", 0);
    return next;
}

static void ended(HANDLE batch) {
    BOOL done;
    SetLastError(1234);
    done = EndDeferWindowPos(batch);
    said("end", (DWORD)done);
}

static void placed(HWND hwnd) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    put(named(hwnd));
    number(" left=", (DWORD)rect.left);
    number(" top=", (DWORD)rect.top);
    number(" right=", (DWORD)rect.right);
    number(" bottom=", (DWORD)rect.bottom);
    put("\r\n");
}

static HWND child(HWND parent, int x, int y) {
    return CreateWindowExA(0, "SakeDeferClass", "", WS_CHILD | WS_VISIBLE, x, y, 20, 20, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void case_of(const char *name) {
    put("-- ");
    put(name);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HANDLE batch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = child_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDeferClass";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SakeDeferClass", "", WS_POPUP, 100, 100, 200, 120, NULL, NULL, wc.instance, NULL);
    other_top = CreateWindowExA(0, "SakeDeferClass", "", WS_POPUP, 100, 100, 200, 120, NULL, NULL, wc.instance, NULL);
    a = child(top, 0, 0);
    b = child(top, 40, 0);
    stray = child(other_top, 0, 0);
    listening = 1;

    case_of("two moves");
    batch = begun(2);
    batch = deferred(batch, a, 5, 6, 30, 31, MOVE);
    batch = deferred(batch, b, 50, 7, 33, 34, MOVE);
    case_of("end");
    ended(batch);
    placed(a);
    placed(b);
    case_of("end again");
    ended(batch);

    case_of("same window twice, grown past the count");
    batch = begun(1);
    batch = deferred(batch, a, 1, 2, 10, 11, MOVE);
    batch = deferred(batch, b, 3, 4, 12, 13, MOVE);
    batch = deferred(batch, a, 8, 9, 14, 15, MOVE);
    case_of("end");
    ended(batch);
    placed(a);
    placed(b);

    case_of("nothing moves");
    batch = begun(1);
    batch = deferred(batch, a, 8, 9, 14, 15, MOVE);
    case_of("end");
    ended(batch);

    case_of("empty");
    batch = begun(0);
    ended(batch);
    case_of("negative count");
    begun(-1);
    case_of("bad batches");
    ended(NULL);
    ended((HANDLE)0x1234);
    deferred(NULL, a, 1, 1, 2, 2, MOVE);
    deferred((HANDLE)0x1234, a, 1, 1, 2, 2, MOVE);

    case_of("no window");
    batch = begun(1);
    deferred(batch, NULL, 1, 1, 2, 2, MOVE);
    ended(batch);
    case_of("another parent");
    batch = begun(2);
    batch = deferred(batch, a, 2, 2, 16, 17, MOVE);
    deferred(batch, stray, 3, 3, 18, 19, MOVE);
    case_of("end");
    ended(batch);
    placed(a);

    case_of("the same place twice");
    batch = begun(2);
    batch = deferred(batch, a, 4, 4, 20, 21, MOVE);
    batch = deferred(batch, a, 4, 4, 20, 21, MOVE);
    case_of("end");
    ended(batch);
    case_of("moved and only resized");
    batch = begun(2);
    batch = deferred(batch, a, 24, 25, 20, 21, MOVE);
    batch = deferred(batch, b, 0, 0, 22, 23, MOVE | 0x0002);
    case_of("end");
    ended(batch);
    case_of("reorder");
    batch = begun(2);
    batch = deferred(batch, b, 0, 0, 0, 0, 0x0013);
    batch = deferred(batch, a, 26, 27, 24, 25, MOVE);
    case_of("end");
    ended(batch);
    ShowWindow(b, 0);
    case_of("show");
    batch = begun(2);
    batch = deferred(batch, b, 0, 0, 0, 0, 0x0057);
    batch = deferred(batch, a, 28, 29, 26, 27, MOVE);
    case_of("end");
    ended(batch);
    ExitProcess(42);
}
