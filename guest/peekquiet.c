/*
 * 空の列を見た PeekMessageA の後で、列にメッセージが入る道ごとに、次の PeekMessageA がそれを取り出すことを
 * 確かめるゲスト。sake の kernelbase.dll の PeekMessageA は、列が空と分かっている間は互換層へ入らずに 0 を
 * 返す (crates/sake/src/win/user32/peek.rs)。その印は、同じスレッドの API (投函)、他のスレッドの API (投函)、
 * タイマーの期限のどれでも消えなければならない。
 * 行: <場合>.empty=<空のときの答え>、<場合>.got=<message> <wParam> (取り出せなければ none)。
 */
#include "out.h"
#include "user.h"

static HWND win;

#define WM_USER 0x0400u

/* 他のスレッドから投函するメッセージ。 */
#define WM_FROM_THREAD (WM_USER + 3u)
/* 取り出せるまで PeekMessageA を回す時間の上限 (ミリ秒)。回数で区切ると、列が空のときの PeekMessageA が
 * 速い Windows 実機では 20 ミリ秒のタイマーの期限より先に回し終える (CI で 200 万回が期限前に終わった)。 */
#define SPIN_MILLISECONDS 2000u

IMPORT DWORD WINAPI GetTickCount(void);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
    }
}

static void show_empty(const char *name) {
    MSG m;
    put(name);
    put(".empty=");
    put_hex((DWORD)PeekMessageA(&m, NULL, 0, 0, PM_REMOVE));
    put("\r\n");
}

static void show_got(const char *name, BOOL got, const MSG *m) {
    put(name);
    put(".got=");
    if (!got) {
        put("none\r\n");
        return;
    }
    put_hex(m->message);
    put(" ");
    put_hex(m->wparam);
    put("\r\n");
}

/* `message` を取り出せるまで、選び方の無い PeekMessageA を回す。 */
static void spin(const char *name, UINT message) {
    MSG m;
    DWORD start = GetTickCount();
    while (GetTickCount() - start < SPIN_MILLISECONDS) {
        if (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE) && m.message == message) {
            show_got(name, TRUE, &m);
            return;
        }
    }
    show_got(name, FALSE, &m);
}

static DWORD WINAPI poster(LPVOID parameter) {
    (void)parameter;
    PostMessageA(win, WM_FROM_THREAD, 3, 0);
    return 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    MSG m;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "peekquiet";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "peekquiet", "peekquiet", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    /* 同じスレッドの投函。 */
    show_empty("self");
    PostMessageA(win, WM_USER + 1u, 1, 0);
    show_got("self", PeekMessageA(&m, NULL, 0, 0, PM_REMOVE), &m);

    /* 空の後の、番号の範囲を選ぶ PeekMessageA と、ウィンドウを選ぶ PeekMessageA。 */
    show_empty("filter");
    PostMessageA(win, WM_USER + 2u, 2, 0);
    show_got("filter.range", PeekMessageA(&m, NULL, WM_USER + 2u, WM_USER + 2u, PM_NOREMOVE), &m);
    show_got("filter.window", PeekMessageA(&m, win, 0, 0, PM_REMOVE), &m);

    /* 他のスレッドの投函。 */
    show_empty("thread");
    thread = CreateThread(NULL, 0, poster, NULL, 0, NULL);
    spin("thread", WM_FROM_THREAD);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);

    /* タイマーの期限 (作った後の空の答えは、期限の前)。 */
    SetTimer(win, 7, 20, NULL);
    show_empty("timer");
    spin("timer", WM_TIMER);
    KillTimer(win, 7);
    drain();

    DestroyWindow(win);
    drain();
    ExitProcess(42);
}
