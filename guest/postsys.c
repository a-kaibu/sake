/*
 * WM_USER より下のメッセージ (システムの範囲) を PostMessageA で投函したときの答えと、PeekMessageA で取り出した
 * 中身を番号ごとに確かめるゲスト。同じ答えの続く番号は一行にまとめる。ポインタを渡すメッセージは投函できず、
 * 文字を渡すメッセージは ANSI と Unicode の間を往復するので wParam が変わりうる。
 * 行: <宛先と lParam>.<最初>-<最後>=<戻り値> <最後のエラー>。成功して投函した値のまま一つ取り出せたか、失敗して
 * 取り出せなかった wParam は書かず、他は <wParam>:<取り出した数>/<wParam の差>/<lParam の差> を続ける
 * (差は投函した値との排他的論理和)。
 *
 * 投函しない範囲: ポインター・タッチ (0x230-0x257)、DWM と拡大率 (0x2E0-0x349)、DDE (0x3E0-0x3FF)。Windows は
 * これらの lParam をハンドルや内部の構造体として扱い、でたらめな値では自分のヒープを壊して落ちる
 * (STATUS_HEAP_CORRUPTION)。lParam の先を読んでから断るメッセージ (reads_lparam) は NULL だけで投函する: 他の lParam の答えは
 * 番地が読めるかと構造体の中身で変わる (実測は docs/measured/user32.md)。
 */
#include "out.h"
#include "user.h"

/* 投函する前に置く最後のエラー。 */
#define ERROR_BEFORE 0x1234u
/* ポインタとして読めない lParam。 */
#define UNREADABLE 0x55667788u
/* 読める lParam の先の大きさ (メッセージの構造体より大きい)。 */
#define READABLE_SIZE 4096
/* 番号ごとに投函する wParam の数。 */
#define WPARAMS 6
/* 投函したメッセージを探して取り出す数の上限。 */
#define MOST_PEEKS 16

static const DWORD wparams[WPARAMS] = {0u, 0x41u, 0x81u, 0xE9u, 0x4E9Cu, 0x11223344u};

/* 読める lParam の先 (中身は全て 0)。 */
static DWORD readable[READABLE_SIZE / sizeof(DWORD)];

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

static void post_one(HWND hwnd, UINT message, DWORD wparam, DWORD lparam, SEEN *seen) {
    MSG m;
    int i;
    drain();
    SetLastError(ERROR_BEFORE);
    seen->ret = (DWORD)PostMessageA(hwnd, message, wparam, (LPARAM)lparam);
    seen->error = GetLastError();
    seen->found = 0;
    seen->wdiff = 0;
    seen->ldiff = 0;
    for (i = 0; i < MOST_PEEKS && PeekMessageA(&m, NULL, 0, 0, PM_REMOVE); i++) {
        if (m.hwnd == hwnd && m.message == message) {
            seen->found++;
            seen->wdiff = m.wparam ^ wparam;
            seen->ldiff = (DWORD)m.lparam ^ lparam;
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
        if (seen[i].ret == seen[0].ret && seen[i].error == seen[0].error && seen[i].found == seen[i].ret && seen[i].wdiff == 0 && seen[i].ldiff == 0) {
            continue;
        }
        put(" ");
        put_hex(wparams[i]);
        put(":");
        put_hex(seen[i].found);
        put("/");
        put_hex(seen[i].wdiff);
        put("/");
        put_hex(seen[i].ldiff);
    }
    put("\r\n");
}

/* 断る前に lParam の先を読むメッセージか。 */
static BOOL reads_lparam(DWORD message) {
    static const unsigned short listed[] = {0x0001u, 0x002Bu, 0x002Cu, 0x002Du, 0x0038u, 0x0039u, 0x0046u, 0x0047u, 0x004Au, 0x0053u, 0x0081u, 0x0083u, 0x0087u,
                                  0x0119u, 0x011Au, 0x011Cu, 0x0124u, 0x0164u, 0x0213u, 0x0220u, 0x022Au, 0x022Bu, 0x022Du, 0x022Eu, 0x022Fu};
    int i;
    for (i = 0; i < (int)(sizeof(listed) / sizeof(listed[0])); i++) {
        if (listed[i] == message) {
            return TRUE;
        }
    }
    return FALSE;
}

/* `first` から `last` までの番号を lParam `lparam` で `hwnd` へ投函し、同じ答えの続く番号をまとめて書く。 */
static void sweep(const char *name, HWND hwnd, DWORD lparam, DWORD first, DWORD last) {
    SEEN run[WPARAMS];
    SEEN now[WPARAMS];
    DWORD start = first;
    DWORD message;
    BOOL running = FALSE;
    int i;
    for (message = first; message <= last; message++) {
        if (lparam != 0 && reads_lparam(message)) {
            if (running) {
                show(name, start, message - 1, run);
            }
            running = FALSE;
            continue;
        }
        for (i = 0; i < WPARAMS; i++) {
            post_one(hwnd, message, wparams[i], lparam, &now[i]);
        }
        if (running && !same(run, now)) {
            show(name, start, message - 1, run);
            start = message;
        }
        if (!running) {
            start = message;
        }
        running = TRUE;
        for (i = 0; i < WPARAMS; i++) {
            run[i].ret = now[i].ret;
            run[i].error = now[i].error;
            run[i].found = now[i].found;
            run[i].wdiff = now[i].wdiff;
            run[i].ldiff = now[i].ldiff;
        }
    }
    if (running) {
        show(name, start, last, run);
    }
}

/* 投函するシステムの範囲と、WM_USER からの初めの二つ。 */
static void ranges(const char *name, HWND hwnd, DWORD lparam) {
    sweep(name, hwnd, lparam, 0x0000u, 0x022Fu);
    sweep(name, hwnd, lparam, 0x0258u, 0x02DFu);
    sweep(name, hwnd, lparam, 0x034Au, 0x03DFu);
    sweep(name, hwnd, lparam, 0x0400u, 0x0402u);
}

/* 投函の順のまま取り出すこと。 */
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
    ranges("win", win, UNREADABLE);
    ranges("win.null", win, 0);
    ranges("win.readable", win, (DWORD)readable);
    ranges("thread", NULL, UNREADABLE);
    ranges("thread.null", NULL, 0);
    sweep("top", win, UNREADABLE, 0xBFFEu, 0xC001u);
    sweep("last", win, UNREADABLE, 0xFFFEu, 0x10002u);
    sweep("carry", win, UNREADABLE, 0x10110u, 0x10112u);
    sweep("edge", win, UNREADABLE, 0x1FFFEu, 0x20001u);
    sweep("huge", win, UNREADABLE, 0x7FFFFFFEu, 0x80000001u);
    order(win);
    DestroyWindow(win);
    gone("gone.command", win, 0x0111u);
    gone("gone.settext", win, 0x000Cu);
    gone("gone.high", win, 0x10111u);
    gone("gone.huge", win, 0x7FFFFFFFu);
    ExitProcess(42);
}
