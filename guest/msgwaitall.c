/*
 * 全てを待つ MsgWaitForMultipleObjects のゲスト (user32)。体験版 2037 (Softpal の PAL.dll) は、音のスレッドの終わりを
 * MsgWaitForMultipleObjects(1, &thread, TRUE, 1, 0x4BF) で待ち、フレームの間を (0xC, handles, FALSE, 10, 0x4BF) で待つ。
 * 0x4BF は QS_ALLINPUT から QS_SENDMESSAGE を除いた種類。
 *
 * - now.*: 待たずに決まる答え (対象が無い、対象だけ、入力だけ)。
 * - block.*: 別のスレッドが後から対象をシグナルにする・投函する・両方を順にする・両方を逆の順にする・タイマの期限が来る。
 * - thread.*: 入力があるときのスレッドの終わり。
 * - late.*: 片方だけで期限が切れる。自動のイベントは取られないまま残る (kept)。
 * - taken: 待ちが解けると自動のイベントは取られる。
 * - two.*: 二つの対象の片方だけと、両方。
 * - sent.*: 別のスレッドが SendMessageA している間 (対象はシグナル)。
 * - any.*: 0x4BF で「どれか」を待つ。
 * - stale.*: 対象の揃わないまま期限の切れた「全て」の待ちの後の、次の待ち・WaitMessage・GetMessageA。
 * 各行は答えと、前に 1234 にした最後のエラー。時間は書かない。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI WaitMessage(void);

#define MARK 1234u
#define WM_APP 0x8000u
#define QS_ALLINPUT 0x04FFu
#define QS_PAL 0x04BFu
#define QS_KEY 0x0001u

#define STEP_SIGNAL 1u
#define STEP_POST 2u
#define STEP_SEND 3u

static HWND win;
static HANDLE manual, automatic, ready;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP + 1) {
        return 0x77;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void wait(const char *name, DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask) {
    DWORD got;
    SetLastError(MARK);
    got = MsgWaitForMultipleObjects(count, handles, all, millis, mask);
    row(name, got);
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

/* 一度の仕事: 下の 4 ビットを先に、次の 4 ビットを後に、それぞれ 50 ミリ秒待ってからする。 */
static DWORD WINAPI worker(LPVOID parameter) {
    DWORD steps = (DWORD)parameter;
    while (steps != 0) {
        Sleep(50);
        switch (steps & 0xFu) {
        case STEP_SIGNAL:
            SetEvent(manual);
            break;
        case STEP_POST:
            PostMessageA(win, WM_APP, 0, 0);
            break;
        default:
            SetEvent(ready);
            SendMessageA(win, WM_APP + 1, 0, 0);
            break;
        }
        steps >>= 4;
    }
    return 0;
}

static HANDLE start(DWORD steps) {
    DWORD id;
    return CreateThread(NULL, 0, worker, (LPVOID)steps, 0, &id);
}

static void finish(HANDLE thread) {
    WaitForSingleObject(thread, 5000);
    CloseHandle(thread);
    ResetEvent(manual);
    drain();
}

/* 投函があって対象の揃わない「全て」の待ちの期限を切らせてから、列を空にする。 */
static void stale(void) {
    HANDLE pair[2];
    pair[0] = manual;
    pair[1] = automatic;
    PostMessageA(win, WM_APP, 0, 0);
    wait("stale", 2, pair, TRUE, 0, QS_PAL);
    drain();
}

/* 残った合図と次の待ち。 */
static void stales(void) {
    HANDLE thread;
    MSG m;
    stale();
    wait("stale.any", 1, &manual, FALSE, 0, QS_PAL);
    wait("stale.any.again", 1, &manual, FALSE, 0, QS_PAL);

    stale();
    SetEvent(manual);
    wait("stale.object", 1, &manual, FALSE, 0, QS_PAL);
    ResetEvent(manual);
    wait("stale.object.after", 1, &manual, FALSE, 0, QS_PAL);
    wait("stale.object.again", 1, &manual, FALSE, 0, QS_PAL);

    stale();
    PostMessageA(win, WM_APP, 0, 0);
    wait("stale.post", 1, &manual, FALSE, 0, QS_PAL);
    drain();
    wait("stale.post.after", 1, &manual, FALSE, 0, QS_PAL);
    wait("stale.post.again", 1, &manual, FALSE, 0, QS_PAL);

    stale();
    wait("stale.key", 1, &manual, FALSE, 0, QS_KEY);
    wait("stale.key.again", 1, &manual, FALSE, 0, QS_KEY);

    stale();
    thread = start(STEP_POST);
    SetLastError(MARK);
    row("stale.message", (DWORD)WaitMessage());
    row("stale.message.peek", (DWORD)PeekMessageA(&m, NULL, 0, 0, PM_REMOVE));
    finish(thread);
    wait("stale.message.after", 1, &manual, FALSE, 0, QS_PAL);

    stale();
    thread = start(STEP_POST);
    SetLastError(MARK);
    row("stale.get", (DWORD)GetMessageA(&m, NULL, 0, 0));
    finish(thread);
    wait("stale.get.after", 1, &manual, FALSE, 0, QS_PAL);

    stale();
    PostMessageA(win, WM_APP, 0, 0);
    row("stale.ready", (DWORD)GetMessageA(&m, NULL, 0, 0));
    wait("stale.ready.after", 1, &manual, FALSE, 0, QS_PAL);
    wait("stale.ready.again", 1, &manual, FALSE, 0, QS_PAL);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HANDLE thread;
    HANDLE pair[2];
    MSG m;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgwaitall: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "msgwaitall";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgwaitall", "msgwaitall", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    manual = CreateEventA(NULL, TRUE, FALSE, NULL);
    automatic = CreateEventA(NULL, FALSE, FALSE, NULL);
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    drain();

    wait("now.none.quiet", 0, NULL, TRUE, 0, QS_ALLINPUT);
    PostMessageA(win, WM_APP, 0, 0);
    wait("now.none.post", 0, NULL, TRUE, 0, QS_ALLINPUT);
    wait("now.none.again", 0, NULL, TRUE, 0, QS_ALLINPUT);
    drain();

    PostMessageA(win, WM_APP, 0, 0);
    thread = start(STEP_SIGNAL);
    wait("block.signal", 1, &manual, TRUE, 5000, QS_ALLINPUT);
    wait("block.signal.again", 1, &manual, TRUE, 0, QS_ALLINPUT);
    finish(thread);

    SetEvent(manual);
    thread = start(STEP_POST);
    wait("block.post", 1, &manual, TRUE, 5000, QS_ALLINPUT);
    finish(thread);

    thread = start(STEP_SIGNAL | (STEP_POST << 4));
    wait("block.signal.post", 1, &manual, TRUE, 5000, QS_ALLINPUT);
    finish(thread);

    thread = start(STEP_POST | (STEP_SIGNAL << 4));
    wait("block.post.signal", 1, &manual, TRUE, 5000, QS_PAL);
    finish(thread);

    SetEvent(manual);
    SetTimer(win, 9, 10, NULL);
    wait("block.timer", 1, &manual, TRUE, 5000, QS_PAL);
    KillTimer(win, 9);
    ResetEvent(manual);
    drain();

    thread = start(STEP_POST);
    wait("thread.exit", 1, &thread, TRUE, 5000, QS_PAL);
    PostMessageA(win, WM_APP, 0, 0);
    wait("thread.over", 1, &thread, TRUE, 1, QS_PAL);
    finish(thread);
    PostMessageA(win, WM_APP, 0, 0);
    wait("late.input", 1, &manual, TRUE, 20, QS_PAL);
    wait("late.input.again", 1, &manual, TRUE, 20, QS_PAL);
    drain();
    SetEvent(automatic);
    wait("late.signal", 1, &automatic, TRUE, 20, QS_PAL);
    row("late.signal.kept", WaitForSingleObject(automatic, 0));

    SetEvent(automatic);
    PostMessageA(win, WM_APP, 0, 0);
    wait("taken.wait", 1, &automatic, TRUE, 1, QS_PAL);
    row("taken.left", WaitForSingleObject(automatic, 0));
    drain();

    pair[0] = manual;
    pair[1] = automatic;
    SetEvent(automatic);
    PostMessageA(win, WM_APP, 0, 0);
    wait("two.one", 2, pair, TRUE, 20, QS_PAL);
    row("two.one.kept", WaitForSingleObject(automatic, 0));
    drain();
    SetEvent(automatic);
    PostMessageA(win, WM_APP, 0, 0);
    thread = start(STEP_SIGNAL);
    wait("two.both", 2, pair, TRUE, 5000, QS_PAL);
    row("two.both.left", WaitForSingleObject(automatic, 0));
    finish(thread);

    SetEvent(manual);
    thread = start(STEP_SEND);
    WaitForSingleObject(ready, 5000);
    Sleep(200);
    wait("sent.all", 1, &manual, TRUE, 0, QS_PAL);
    wait("sent.any", 0, NULL, FALSE, 0, QS_PAL);
    SetLastError(MARK);
    row("sent.peek", (DWORD)PeekMessageA(&m, NULL, 0, 0, PM_REMOVE));
    finish(thread);

    wait("any.quiet", 1, &manual, FALSE, 10, QS_PAL);
    PostMessageA(win, WM_APP, 0, 0);
    wait("any.post", 1, &manual, FALSE, 10, QS_PAL);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("any.peeked", 1, &manual, FALSE, 10, QS_PAL);
    drain();
    SetEvent(manual);
    wait("any.signal", 1, &manual, FALSE, 10, QS_PAL);
    ResetEvent(manual);
    SetTimer(win, 10, 10, NULL);
    wait("any.timer", 1, &manual, FALSE, 5000, QS_PAL);
    KillTimer(win, 10);
    drain();
    stales();
    put("msgwaitall: end\r\n");
    ExitProcess(42);
}
