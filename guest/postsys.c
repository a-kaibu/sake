/*
 * WM_USER より下のメッセージ (システムの範囲) を PostMessageA で投函したときの答えと、PeekMessageA で取り出した
 * 中身を全ての番号で確かめるゲスト。同じ答えの続く番号は一行にまとめる。ポインタを渡すメッセージは投函できず、
 * 文字を渡すメッセージは ANSI と Unicode の間を往復するので wParam が変わりうる。
 * 行: <宛先>.<最初>-<最後>=<戻り値> <最後のエラー> と、wParam ごとの <取り出した数>/<wParam の差>/<lParam の差>
 * (差は投函した値との排他的論理和。0 なら同じ)。
 */
#include "out.h"
#include "user.h"

/* 投函する前に置く最後のエラー。 */
#define ERROR_BEFORE 0x1234u
/* 投函する lParam (ポインタとして読めない番地)。 */
#define POSTED_LPARAM 0x55667788u
/* 番号ごとに投函する wParam の数。 */
#define WPARAMS 6
/* 投函したメッセージを探して取り出す数の上限。 */
#define MOST_PEEKS 16

static const DWORD wparams[WPARAMS] = {0u, 0x41u, 0x81u, 0xE9u, 0x4E9Cu, 0x11223344u};

typedef struct {
    DWORD ret;
    DWORD error;
    DWORD found;
    DWORD wdiff;
    DWORD ldiff;
} SEEN;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void drain(void) {
    MSG m;
    int i;
    for (i = 0; i < MOST_PEEKS && PeekMessageA(&m, NULL, 0, 0, PM_REMOVE); i++) {
    }
}

static void post_one(HWND hwnd, UINT message, DWORD wparam, SEEN *seen) {
    MSG m;
    int i;
    drain();
    SetLastError(ERROR_BEFORE);
    seen->ret = (DWORD)PostMessageA(hwnd, message, wparam, (LPARAM)POSTED_LPARAM);
    seen->error = GetLastError();
    seen->found = 0;
    seen->wdiff = 0;
    seen->ldiff = 0;
    for (i = 0; i < MOST_PEEKS && PeekMessageA(&m, NULL, 0, 0, PM_REMOVE); i++) {
        if (m.hwnd == hwnd && m.message == message) {
            seen->found++;
            seen->wdiff = m.wparam ^ wparam;
            seen->ldiff = (DWORD)m.lparam ^ POSTED_LPARAM;
        }
    }
}

static BOOL same(const SEEN *a, const SEEN *b) {
    int i;
    for (i = 0; i < WPARAMS; i++) {
        if (a[i].ret != b[i].ret || a[i].error != b[i].error || a[i].found != b[i].found || a[i].wdiff != b[i].wdiff || a[i].ldiff != b[i].ldiff) {
            return FALSE;
        }
    }
    return TRUE;
}

static void show(const char *name, DWORD first, DWORD last, const SEEN *seen) {
    int i;
    put(name);
    put(".");
    put_hex(first);
    put("-");
    put_hex(last);
    put("=");
    put_hex(seen[0].ret);
    put(" ");
    put_hex(seen[0].error);
    for (i = 0; i < WPARAMS; i++) {
        put(" ");
        put_hex(seen[i].found);
        put("/");
        put_hex(seen[i].wdiff);
        put("/");
        put_hex(seen[i].ldiff);
    }
    put("\r\n");
}

/* `first` から `last` までの番号を `hwnd` へ投函し、同じ答えの続く番号をまとめて書く。 */
static void sweep(const char *name, HWND hwnd, DWORD first, DWORD last) {
    SEEN run[WPARAMS];
    SEEN now[WPARAMS];
    DWORD start = first;
    DWORD message;
    int i;
    for (message = first; message <= last; message++) {
        for (i = 0; i < WPARAMS; i++) {
            post_one(hwnd, message, wparams[i], &now[i]);
        }
        if (message != first && !same(run, now)) {
            show(name, start, message - 1, run);
            start = message;
        }
        for (i = 0; i < WPARAMS; i++) {
            run[i].ret = now[i].ret;
            run[i].error = now[i].error;
            run[i].found = now[i].found;
            run[i].wdiff = now[i].wdiff;
            run[i].ldiff = now[i].ldiff;
        }
    }
    show(name, start, last, run);
}

/* 投函の順のまま取り出し、DispatchMessageA が手続きへ渡すこと。 */
static void order(HWND hwnd) {
    MSG m;
    int i;
    drain();
    PostMessageA(hwnd, 0x0400u, 1, 0);
    PostMessageA(hwnd, 0x0111u, 0x9C4F, 0);
    PostMessageA(hwnd, 0x0401u, 2, 0);
    for (i = 0; i < 3; i++) {
        BOOL got = PeekMessageA(&m, hwnd, 0, 0, PM_REMOVE);
        put("order=");
        put_hex((DWORD)got);
        put(" ");
        put_hex(got ? m.message : 0);
        put(" ");
        put_hex(got ? m.wparam : 0);
        put("\r\n");
    }
}

/* 無効なウィンドウへの投函。 */
static void gone(const char *name, HWND hwnd, UINT message) {
    SetLastError(ERROR_BEFORE);
    put(name);
    put("=");
    put_hex((DWORD)PostMessageA(hwnd, message, 0, 0));
    put(" ");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND win;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "postsys";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "postsys", "postsys", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    sweep("win", win, 0u, 0x0402u);
    sweep("thread", NULL, 0u, 0x0402u);
    sweep("top", win, 0xBFFEu, 0xC001u);
    sweep("last", win, 0xFFFEu, 0x10002u);
    sweep("carry", win, 0x10110u, 0x10112u);
    sweep("huge", win, 0x7FFFFFFEu, 0x80000001u);
    order(win);
    DestroyWindow(win);
    gone("gone.command", win, 0x0111u);
    gone("gone.settext", win, 0x000Cu);
    gone("gone.high", win, 0x10111u);
    ExitProcess(42);
}
