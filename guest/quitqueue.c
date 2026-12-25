/*
 * WM_QUIT を取り出す条件のゲスト。WM_QUIT は選び方 (ウィンドウ・範囲) に関わらず出るが、列に投函が一つでも
 * 残っていれば (選び方に合わなくても、終了の後に投函したものでも) 出ない。期限を過ぎたタイマは妨げず、WM_QUIT が先に出る。
 * 範囲の上限が下限より小さければ、範囲は閉区間 [上限, 下限] の外側 (p.rev)。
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

static void all(const char *name) {
    take(name, NULL, 0, 0, PM_REMOVE, 3);
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "quitqueue";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "quitqueue", "quitqueue", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "quitqueue", "quitqueue2", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    /* u1: 合わない投函が残る (範囲 WM_TIMER)。 */
    PostMessageA(win, WM_APP + 1, 1, 0);
    PostQuitMessage(1);
    take("u1", NULL, WM_TIMER, WM_TIMER, PM_REMOVE, 1);
    all("u1all");

    /* u2: もう一つのウィンドウ宛ての投函が残り、自分のウィンドウを選ぶ。 */
    PostMessageA(other, WM_APP + 2, 2, 0);
    PostQuitMessage(2);
    take("u2", win, 0, 0, PM_REMOVE, 1);
    all("u2all");

    /* u3: スレッド宛ての投函が残り、自分のウィンドウを選ぶ。 */
    PostMessageA(NULL, WM_APP + 3, 3, 0);
    PostQuitMessage(3);
    take("u3", win, 0, 0, PM_REMOVE, 1);
    all("u3all");

    /* u4: ウィンドウ宛ての投函が残り、-1 (スレッド宛てだけ) を選ぶ。 */
    PostMessageA(win, WM_APP + 4, 4, 0);
    PostQuitMessage(4);
    take("u4", (HWND)-1, 0, 0, PM_REMOVE, 1);
    all("u4all");

    /* u5: 期限を過ぎたタイマが残り、範囲で外す。 */
    SetTimer(win, 5, 10, NULL);
    Sleep(60);
    PostQuitMessage(5);
    take("u5", NULL, WM_APP, WM_APP + 10, PM_REMOVE, 1);
    KillTimer(win, 5);
    all("u5all");

    /* u6: 期限を過ぎたタイマと終了の順。 */
    SetTimer(win, 6, 10, NULL);
    Sleep(60);
    PostQuitMessage(6);
    take("u6", NULL, 0, 0, PM_REMOVE, 2);
    // 次の周期は測らない。終了と最初のタイマを取り、周期を止めてから列を調べる。
    KillTimer(win, 6);
    {
        MSG m;
        BOOL got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
        show("u6", 2, got, &m);
    }
    drain();

    /* u7: 合わない投函が残り、残して見る。 */
    PostMessageA(win, WM_APP + 7, 7, 0);
    PostQuitMessage(7);
    take("u7", NULL, WM_TIMER, WM_TIMER, PM_NOREMOVE, 1);
    all("u7all");

    /* u8: 終了の後に投函した合わないメッセージ。 */
    PostQuitMessage(8);
    PostMessageA(win, WM_APP + 8, 8, 0);
    take("u8", NULL, WM_TIMER, WM_TIMER, PM_REMOVE, 1);
    all("u8all");

    /* u9: 合わない投函を取り除くと終了が出るか。 */
    PostMessageA(win, WM_APP, 9, 0);
    PostQuitMessage(9);
    take("u9a", NULL, WM_APP + 1, WM_APP + 2, PM_REMOVE, 1);
    take("u9b", NULL, WM_APP, WM_APP, PM_REMOVE, 1);
    take("u9c", NULL, WM_APP + 1, WM_APP + 2, PM_REMOVE, 1);
    all("u9all");


    /* u11: 二つの合わない投函、一つ取り除いても終了は出ないか。 */
    PostMessageA(win, WM_APP + 1, 11, 0);
    PostMessageA(win, WM_APP + 2, 12, 0);
    PostQuitMessage(11);
    take("u11a", NULL, WM_APP + 1, WM_APP + 1, PM_REMOVE, 1);
    take("u11b", NULL, WM_TIMER, WM_TIMER, PM_REMOVE, 1);
    all("u11all");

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
