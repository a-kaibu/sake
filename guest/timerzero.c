/*
 * ウィンドウのタイマの番号 0 のゲスト (user32 の SetTimer・KillTimer)。体験版 f5b8 (Crowd) は SetTimer(ウィンドウ, 0, ..) を呼ぶ。
 *
 * - <場合>.set: SetTimer の答えと最後のエラー (前に 1234 にする)。
 * - <場合>.<何個目>: 期限の後に取り出したメッセージ (message wParam lParam が手続きか hwnd: 1 自分、0 NULL、2 他)、無ければ none。
 * - <場合>.kill: KillTimer の答えと最後のエラー。kill2 は同じものをもう一度。
 *
 * 周期は 200 ms で、300 ms 待ってから取り出す (二つの取り出しの間に次の周期が来ないように。50 ms では CI の Windows で
 * 二つ目の WM_TIMER が来ることがあった)。
 *
 * 場合: zero (番号 0・手続きなし)、again (番号 0 を置き直す)、proczero (番号 0・手続きあり)、one (比べに番号 1)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u

static HWND win;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void CALLBACK tick(HWND hwnd, UINT msg, UINT_PTR id, DWORD time) {
    (void)hwnd;
    (void)msg;
    (void)id;
    (void)time;
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
    }
}

static void set(const char *name, UINT_PTR id, TIMERPROC callback) {
    UINT_PTR got;
    SetLastError(MARK);
    got = SetTimer(win, id, 200, callback);
    put(name);
    put(".set=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void take(const char *name, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        MSG m;
        BOOL got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
        put(name);
        put(".");
        put_hex(i);
        if (!got) {
            put("=none\r\n");
            continue;
        }
        put("=");
        put_hex(m.message);
        put(" ");
        put_hex(m.wparam);
        put(" ");
        put_hex(m.lparam == 0 ? 0u : (m.lparam == (LPARAM)tick ? 1u : 2u));
        put(" ");
        put_hex(m.hwnd == win ? 1u : m.hwnd == NULL ? 0u : 2u);
        put("\r\n");
    }
}

static void kill(const char *name, UINT_PTR id) {
    BOOL done;
    SetLastError(MARK);
    done = KillTimer(win, id);
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timerzero: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "timerzero";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "timerzero", "timerzero", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    set("zero", 0, NULL);
    Sleep(300);
    take("zero", 2);
    kill("zero.kill", 0);
    kill("zero.kill2", 0);
    drain();

    set("again", 0, NULL);
    set("again2", 0, NULL);
    Sleep(300);
    take("again", 2);
    kill("again.kill", 0);
    drain();

    set("proczero", 0, tick);
    Sleep(300);
    take("proczero", 2);
    kill("proczero.kill", 0);
    drain();

    set("one", 1, NULL);
    Sleep(300);
    take("one", 2);
    kill("one.kill", 1);
    drain();

    DestroyWindow(win);
    drain();
    put("timerzero: end\r\n");
    ExitProcess(42);
}
