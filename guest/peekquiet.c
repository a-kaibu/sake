/*
 * 空の列を見た PeekMessageA の後で、列にメッセージが入る道ごとに、次の PeekMessageA がそれを取り出すことを
 * 確かめるゲスト。sake の kernelbase.dll の PeekMessageA は、列が空と分かっている間は互換層へ入らずに 0 を
 * 返す (crates/sake/src/win/user32/peek.rs)。その印は、同じスレッドの API (投函)、他のスレッドの API (投函)、
 * タイマーの期限のどれでも消えなければならない。印はウィンドウを選ぶ PeekMessageA の空でも、その hwnd と共に立つので、
 * 他の hwnd の PeekMessageA には効かないことも確かめる。
 * 行: <場合>.empty=<空のときの答え>、<場合>.got=<message> <wParam> (取り出せなければ none)。
 */
#include "out.h"
#include "user.h"

static HWND win;
/* 二つ目のウィンドウ (一つ目を選ぶ PeekMessageA の空が、他のウィンドウのメッセージを隠さないことを見る)。 */
static HWND other;

#define WM_USER 0x0400u

/* 他のスレッドから投函するメッセージ。 */
#define WM_FROM_THREAD (WM_USER + 3u)
/* 取り出せるまで PeekMessageA を回す時間の上限 (ミリ秒)。回数で区切ると、列が空のときの PeekMessageA が
 * 速い Windows 実機では 20 ミリ秒のタイマーの期限より先に回し終える (CI で 200 万回が期限前に終わった)。 */
#define SPIN_MILLISECONDS 2000u
/* 時計を読む間に回す PeekMessageA の数。 */
#define SPIN_BETWEEN_CLOCKS 100000u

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

/* `message` を取り出せるまで、ウィンドウ `hwnd` (NULL は全て) の番号の範囲の無い PeekMessageA を回す。 */
static void spin_on(const char *name, HWND hwnd, UINT message) {
    MSG m;
    DWORD i;
    DWORD start = GetTickCount();
    while (GetTickCount() - start < SPIN_MILLISECONDS) {
        /* 時計 (互換層の API) を読む間は、互換層へ入らない PeekMessageA だけを回す (タイマーの期限は、この間に
         * 来ても取り出せなければならない)。 */
        for (i = 0; i < SPIN_BETWEEN_CLOCKS; i++) {
            if (PeekMessageA(&m, hwnd, 0, 0, PM_REMOVE) && m.message == message) {
                show_got(name, TRUE, &m);
                return;
            }
        }
    }
    show_got(name, FALSE, &m);
}

static void spin(const char *name, UINT message) {
    spin_on(name, NULL, message);
}

static DWORD WINAPI poster(LPVOID parameter) {
    (void)parameter;
    PostMessageA(win, WM_FROM_THREAD, 3, 0);
    return 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    MSG m;
    MSG again_m;
    BOOL empty;
    BOOL got;
    BOOL again;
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

    /* ウィンドウを選ぶ PeekMessageA (NScripter は PM_NOREMOVE で自分のウィンドウを覗く)。 */
    put("window.empty=");
    put_hex((DWORD)PeekMessageA(&m, win, 0, 0, PM_NOREMOVE));
    put("\r\n");
    other = CreateWindowExA(0, "peekquiet", "other", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();
    PostMessageA(other, WM_USER + 4u, 4, 0);
    /* 間に互換層の API (出力) を挟まずに、一つ目のウィンドウの空の後で全てと二つ目のウィンドウを覗く。 */
    empty = PeekMessageA(&m, win, 0, 0, PM_NOREMOVE);
    got = PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    again = PeekMessageA(&again_m, other, 0, 0, PM_REMOVE);
    put("window.other.empty=");
    put_hex((DWORD)empty);
    put("\r\n");
    show_got("window.other", got, &m);
    show_got("window.other.again", again, &again_m);

    put("window.thread.empty=");
    put_hex((DWORD)PeekMessageA(&m, win, 0, 0, PM_NOREMOVE));
    put("\r\n");
    thread = CreateThread(NULL, 0, poster, NULL, 0, NULL);
    spin_on("window.thread", win, WM_FROM_THREAD);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);

    SetTimer(win, 8, 20, NULL);
    put("window.timer.empty=");
    put_hex((DWORD)PeekMessageA(&m, win, 0, 0, PM_NOREMOVE));
    put("\r\n");
    spin_on("window.timer", win, WM_TIMER);
    KillTimer(win, 8);
    drain();

    DestroyWindow(other);
    DestroyWindow(win);
    drain();
    ExitProcess(42);
}
