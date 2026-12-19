/*
 * 検査ゲスト: WM_QUIT が出ない条件 (選び方に合わない投函やタイマが列に残るとき、msgq2 の続き)。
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


static void all(const char *name) {
    take(name, NULL, 0, 0, PM_REMOVE, 3);
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "msgq3";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgq3", "msgq3", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "msgq3", "msgq3b", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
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
    take("u6", NULL, 0, 0, PM_REMOVE, 3);
    KillTimer(win, 6);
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

    /* u10: 投函した WM_TIMER が残り、範囲で外す。 */
    PostMessageA(win, WM_TIMER, 10, 0);
    PostQuitMessage(10);
    take("u10", NULL, WM_APP, WM_APP + 10, PM_REMOVE, 1);
    all("u10all");

    /* u11: 二つの合わない投函、一つ取り除いても終了は出ないか。 */
    PostMessageA(win, WM_APP + 1, 11, 0);
    PostMessageA(win, WM_APP + 2, 12, 0);
    PostQuitMessage(11);
    take("u11a", NULL, WM_APP + 1, WM_APP + 1, PM_REMOVE, 1);
    take("u11b", NULL, WM_TIMER, WM_TIMER, PM_REMOVE, 1);
    all("u11all");

    DestroyWindow(win);
    DestroyWindow(other);
    drain();
    ExitProcess(42);
}
