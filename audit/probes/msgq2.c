/*
 * 検査ゲスト: タイマの順と、WM_QUIT を選び方のどの範囲で取り出すか (msgq の続き)。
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

/* 終了を投函してから範囲で 1 回取り、残りを全て取って書く。 */
static void quit_range(const char *name, UINT first, UINT last) {
    PostQuitMessage(3);
    take(name, NULL, first, last, PM_REMOVE, 1);
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "msgq2";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgq2", "msgq2", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "msgq2", "msgq2b", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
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

    /* q: 終了の後、範囲ごとに取る。 */
    quit_range("q.key", 0x100, 0x109);
    quit_range("q.keytimer", 0x100, 0x113);
    quit_range("q.timer", 0x113, 0x113);
    quit_range("q.timer2", 0x113, 0x114);
    quit_range("q.systimer", 0x118, 0x118);
    quit_range("q.paint", 0x0F, 0x0F);
    quit_range("q.mouse", 0x200, 0x20E);
    quit_range("q.ncmouse", 0xA0, 0xAD);
    quit_range("q.quit", 0x12, 0x12);
    quit_range("q.one", 1, 1);
    quit_range("q.app", WM_APP, WM_APP);
    quit_range("q.low", 0, 5);
    quit_range("q.lastzero", 0x13, 0);
    quit_range("q.rev.timer", 0x113, 0x112);
    quit_range("q.rev.app", WM_APP + 8, WM_APP + 6);
    quit_range("q.rev.low", 0x10, 0x05);
    quit_range("q.rev.wide", 0x200, 0x100);
    quit_range("q.rev.all", 0xFFFFFFFFu, 0x1);

    /* p: 範囲の逆順と投函。 */
    PostMessageA(win, WM_APP + 7, 7, 0);
    take("p.rev.inside", NULL, WM_APP + 8, WM_APP + 6, PM_REMOVE, 1);
    drain();
    PostMessageA(win, WM_APP + 7, 7, 0);
    take("p.rev.outside", NULL, WM_APP + 9, WM_APP + 8, PM_REMOVE, 1);
    drain();
    PostMessageA(win, WM_APP + 7, 7, 0);
    take("p.rev.wide", NULL, 0x200, 0x100, PM_REMOVE, 1);
    drain();

    /* w: 投函した WM_TIMER と、範囲 WM_TIMER のみ。 */
    PostMessageA(win, WM_TIMER, 77, 0);
    PostQuitMessage(4);
    take("w.timer", NULL, 0x113, 0x113, PM_REMOVE, 3);
    drain();

    /* k: 投函したキーのメッセージと範囲 WM_KEYFIRST..WM_KEYLAST、終了。 */
    PostMessageA(win, 0x100, 0x41, 0);
    PostQuitMessage(5);
    take("k.key", NULL, 0x100, 0x109, PM_REMOVE, 3);
    drain();

    /* h: 別のウィンドウを選び、範囲 WM_APP で終了。 */
    PostQuitMessage(6);
    take("h.other", other, WM_APP, WM_APP, PM_REMOVE, 1);
    drain();

    DestroyWindow(win);
    DestroyWindow(other);
    drain();
    ExitProcess(42);
}
