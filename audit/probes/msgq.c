/*
 * 検査ゲスト: メッセージの列の取り出しの順と選び方 (WM_QUIT・投函・タイマ)。
 * 行: <場合>.<何個目>=<message> <wParam> <hwnd が自分のウィンドウなら 1、NULL なら 0、他は 2>、無ければ none。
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

/* 列を空にする (WM_QUIT も)。 */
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
    wc.class_name = "msgq";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgq", "msgq", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "msgq", "msgq2", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    /* a: 終了と投函。投函が先か。 */
    PostQuitMessage(7);
    PostMessageA(win, WM_APP + 1, 1, 0);
    take("a", NULL, 0, 0, PM_REMOVE, 3);
    drain();

    /* b: 終了の後、ウィンドウを選ぶ。 */
    PostQuitMessage(8);
    take("b", win, 0, 0, PM_REMOVE, 2);
    drain();

    /* c: 終了の後、範囲で WM_QUIT を外す。 */
    PostQuitMessage(9);
    take("c", NULL, WM_APP, WM_APP + 10, PM_REMOVE, 2);
    drain();

    /* d: 終了の後、-1 (スレッドのメッセージだけ)。 */
    PostQuitMessage(10);
    take("d", (HWND)-1, 0, 0, PM_REMOVE, 2);
    drain();

    /* e: 終了を残して見る、二度。 */
    PostQuitMessage(11);
    take("e", NULL, 0, 0, PM_NOREMOVE, 2);
    take("e2", NULL, 0, 0, PM_REMOVE, 2);
    drain();

    /* f: 期限を過ぎたタイマと終了。 */
    SetTimer(win, 5, 10, NULL);
    Sleep(60);
    PostQuitMessage(12);
    take("f", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 5);
    drain();

    /* g: 期限を過ぎたタイマと投函。 */
    SetTimer(win, 6, 10, NULL);
    Sleep(60);
    PostMessageA(win, WM_APP + 2, 2, 0);
    take("g", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 6);
    drain();

    /* h: 期限を過ぎたタイマを残して見てから取る (何周期過ぎても一つか)。 */
    SetTimer(win, 7, 10, NULL);
    Sleep(100);
    take("h", NULL, 0, 0, PM_NOREMOVE, 1);
    take("h2", NULL, 0, 0, PM_REMOVE, 2);
    KillTimer(win, 7);
    drain();

    /* i: 二つのタイマ (後に設定した方の番号が小さい)。 */
    SetTimer(win, 9, 10, NULL);
    SetTimer(win, 8, 10, NULL);
    Sleep(60);
    take("i", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 8);
    KillTimer(win, 9);
    drain();

    /* j: 二つのウィンドウのタイマ。 */
    SetTimer(other, 1, 10, NULL);
    SetTimer(win, 1, 10, NULL);
    Sleep(60);
    take("j", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 1);
    KillTimer(other, 1);
    drain();

    /* k: 別のウィンドウを選ぶと、もう一方の投函とタイマは出ない。 */
    SetTimer(win, 2, 10, NULL);
    Sleep(60);
    PostMessageA(win, WM_APP + 3, 3, 0);
    take("k", other, 0, 0, PM_REMOVE, 1);
    take("k2", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 2);
    drain();

    /* l: スレッド宛てとウィンドウ宛ての投函の順。 */
    PostMessageA(win, WM_APP + 4, 4, 0);
    PostMessageA(NULL, WM_APP + 5, 5, 0);
    PostMessageA(other, WM_APP + 6, 6, 0);
    take("l", NULL, 0, 0, PM_REMOVE, 4);
    drain();

    /* m: 範囲の上限が下限より小さい (0 と WM_QUIT を跨ぐ)。 */
    PostMessageA(win, WM_APP + 7, 7, 0);
    PostQuitMessage(13);
    take("m", NULL, WM_APP + 8, WM_APP + 6, PM_REMOVE, 3);
    drain();

    /* n: 終了を二度 (後の番号か)。 */
    PostQuitMessage(14);
    PostQuitMessage(15);
    take("n", NULL, 0, 0, PM_REMOVE, 2);
    drain();

    /* o: 範囲 WM_TIMER だけでタイマと投函。 */
    SetTimer(win, 3, 10, NULL);
    Sleep(60);
    PostMessageA(win, WM_APP + 9, 9, 0);
    PostQuitMessage(16);
    take("o", NULL, WM_TIMER, WM_TIMER, PM_REMOVE, 2);
    KillTimer(win, 3);
    drain();

    DestroyWindow(win);
    DestroyWindow(other);
    drain();
    ExitProcess(42);
}
