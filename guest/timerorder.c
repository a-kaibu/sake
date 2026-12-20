/*
 * タイマの WM_TIMER が出る順のゲスト。期限を過ぎたタイマは、期限の後の時計の割り込み (15.625 ミリ秒の格子) が
 * 早いものから出て、同じ割り込みなら後に作ったものから出る。同じ番号で置き直しても作った順は変わらない。
 * 行: <場合>.<何個目>=<message> <wParam> <hwnd: 1 自分、3 もう一つ、0 NULL、2 他>、無ければ none。
 */
#include "out.h"
#include "user.h"

IMPORT void WINAPI Sleep(DWORD ms);

static HWND win;
static HWND other;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void show(const char *name, DWORD index, BOOL got, const MSG *m) {
    put(name);
    put(".");
    put_hex(index);
    if (!got) {
        put("=none\r\n");
        return;
    }
    put("=");
    put_hex(m->message);
    put(" ");
    put_hex(m->wparam);
    put(" ");
    put_hex(m->hwnd == win ? 1u : m->hwnd == other ? 3u : m->hwnd == NULL ? 0u : 2u);
    put("\r\n");
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
    }
}

static void take(const char *name, HWND hwnd, UINT first, UINT last, UINT remove, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        MSG m;
        BOOL got = PeekMessageA(&m, hwnd, first, last, remove);
        show(name, i, got, &m);
    }
}


void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "timerorder";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "timerorder", "timerorder", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "timerorder", "timerorder2", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    /* t1: 番号の小さい方を先に設定。 */
    SetTimer(win, 8, 200, NULL);
    SetTimer(win, 9, 200, NULL);
    Sleep(250);
    take("t1", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 8);
    KillTimer(win, 9);
    drain();

    /* t2: 自分のウィンドウを先に設定。 */
    SetTimer(win, 1, 200, NULL);
    SetTimer(other, 1, 200, NULL);
    Sleep(250);
    take("t2", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 1);
    KillTimer(other, 1);
    drain();

    /* t3: 設定し直した (同じ番号の) タイマは前へ来るか。 */
    SetTimer(win, 8, 200, NULL);
    SetTimer(win, 9, 200, NULL);
    SetTimer(win, 8, 200, NULL);
    Sleep(250);
    take("t3", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 8);
    KillTimer(win, 9);
    drain();

    /* t4: 期限の早い方を先に設定し、両方が過ぎてから取る。 */
    SetTimer(win, 10, 100, NULL);
    SetTimer(win, 11, 200, NULL);
    Sleep(250);
    take("t4", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 10);
    KillTimer(win, 11);
    drain();

    /* t5: 期限の遅い方を先に設定。 */
    SetTimer(win, 12, 200, NULL);
    SetTimer(win, 13, 100, NULL);
    Sleep(250);
    take("t5", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 12);
    KillTimer(win, 13);
    drain();

    /* t6: 三つ。 */
    SetTimer(win, 21, 200, NULL);
    SetTimer(win, 22, 200, NULL);
    SetTimer(win, 23, 200, NULL);
    Sleep(250);
    take("t6", NULL, 0, 0, PM_REMOVE, 4);
    KillTimer(win, 21);
    KillTimer(win, 22);
    KillTimer(win, 23);
    drain();

    DestroyWindow(win);
    DestroyWindow(other);
    drain();
    ExitProcess(42);
}
