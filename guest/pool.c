/*
 * スレッドの置き場 (kernel32 の QueueUserWorkItem・CreateTimerQueue・CreateTimerQueueTimer・ChangeTimerQueueTimer・
 * DeleteTimerQueueTimer・DeleteTimerQueueEx・RegisterWaitForSingleObject・UnregisterWait・UnregisterWaitEx) の縦断シナリオ。
 *
 * - 頼んだ関数がどのスレッドで動くか、引数と始めの状態 (最後のエラー)、答えと最後のエラー、フラグの受け入れ。
 * - 一度きりと繰り返しのタイマー、変えること、消すこと (待たない・終わりを待つ・合図を受ける)、関数の中から消すこと。
 * - 待ちの登録: 合図・時間切れ・一度きり・手動のイベント、外すこと。
 *
 * 時刻とスレッドの番号は書かず、順は全てイベントで揃える。
 */
#include "out.h"

typedef void(WINAPI *WAIT_OR_TIMER)(LPVOID parameter, BOOL timed_out);

IMPORT BOOL WINAPI QueueUserWorkItem(THREAD_START start, LPVOID parameter, DWORD flags);
IMPORT HANDLE WINAPI CreateTimerQueue(void);
IMPORT BOOL WINAPI CreateTimerQueueTimer(HANDLE *timer, HANDLE queue, WAIT_OR_TIMER callback, LPVOID parameter, DWORD due,
                                         DWORD period, DWORD flags);
IMPORT BOOL WINAPI ChangeTimerQueueTimer(HANDLE queue, HANDLE timer, DWORD due, DWORD period);
IMPORT BOOL WINAPI DeleteTimerQueueTimer(HANDLE queue, HANDLE timer, HANDLE completion);
IMPORT BOOL WINAPI DeleteTimerQueueEx(HANDLE queue, HANDLE completion);
IMPORT BOOL WINAPI RegisterWaitForSingleObject(HANDLE *wait, HANDLE object, WAIT_OR_TIMER callback, LPVOID parameter, DWORD ms,
                                               DWORD flags);
IMPORT BOOL WINAPI UnregisterWait(HANDLE wait);
IMPORT BOOL WINAPI UnregisterWaitEx(HANDLE wait, HANDLE completion);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);

#define MARK 0x1234u
#define EXECUTE_IN_IO_THREAD 0x1u
#define EXECUTE_IN_WAIT_THREAD 0x4u
#define EXECUTE_ONLY_ONCE 0x8u
#define EXECUTE_LONG_FUNCTION 0x10u
#define EXECUTE_IN_TIMER_THREAD 0x20u
#define EXECUTE_IN_PERSISTENT_THREAD 0x80u
#define SOON 5000u
#define QUIET 200u

static HANDLE done;
static HANDLE gate;
static HANDLE entered;
static DWORD main_thread;
static DWORD last_parameter;
static DWORD last_error;
static DWORD last_timed_out;
static DWORD last_thread;
static volatile LONG count;
static DWORD goal;

static void say(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE event(BOOL manual) {
    return CreateEventA(NULL, manual, FALSE, NULL);
}

static void waited(const char *name, HANDLE object, DWORD ms) {
    DWORD answer = WaitForSingleObject(object, ms);
    put(name);
    put(" waited=");
    put_hex(answer);
    put("\r\n");
}

static void note(LPVOID parameter, DWORD timed_out) {
    last_error = GetLastError();
    last_parameter = (DWORD)parameter;
    last_timed_out = timed_out;
    last_thread = GetCurrentThreadId();
}

static void noted(const char *name) {
    put(name);
    put(" parameter=");
    put_hex(last_parameter);
    put(" timed_out=");
    put_hex(last_timed_out);
    put(" error=");
    put_hex(last_error);
    put(" other_thread=");
    put_hex(last_thread != main_thread);
    put("\r\n");
}

/* 仕事。 */
static DWORD WINAPI work(LPVOID parameter) {
    note(parameter, 0xFFu);
    SetLastError(0x77u);
    SetEvent(done);
    return 0x55u;
}

static void queue_case(const char *name, DWORD flags) {
    BOOL ok;
    last_parameter = 0;
    SetLastError(MARK);
    ok = QueueUserWorkItem(work, (LPVOID)0x1111u, flags);
    say(name, ok);
    if (ok) {
        waited(name, done, SOON);
        noted(name);
    }
}

static DWORD WINAPI holds(LPVOID parameter) {
    (void)parameter;
    SetEvent(entered);
    WaitForSingleObject(gate, SOON);
    SetEvent(done);
    return 0;
}

static void working(void) {
    queue_case("work.default", 0);
    queue_case("work.io", EXECUTE_IN_IO_THREAD);
    queue_case("work.wait_thread", EXECUTE_IN_WAIT_THREAD);
    queue_case("work.once", EXECUTE_ONLY_ONCE);
    queue_case("work.long", EXECUTE_LONG_FUNCTION);
    queue_case("work.timer_thread", EXECUTE_IN_TIMER_THREAD);
    queue_case("work.persistent", EXECUTE_IN_PERSISTENT_THREAD);
    queue_case("work.flag2", 0x2u);
    queue_case("work.flag40", 0x40u);
    queue_case("work.flag100", 0x100u);
    queue_case("work.flag200", 0x200u);
    queue_case("work.limit4", 0x40000u);
    queue_case("work.flag80000000", 0x80000000u);
    /* 一つ目が止まっている間も、二つ目は動く。 */
    QueueUserWorkItem(holds, NULL, EXECUTE_LONG_FUNCTION);
    waited("work.held", entered, SOON);
    queue_case("work.beside", 0);
    SetEvent(gate);
    waited("work.released", done, SOON);
}

/* タイマー。 */
static void WINAPI ticks(LPVOID parameter, BOOL timed_out) {
    note(parameter, (DWORD)timed_out);
    if ((DWORD)++count == goal) {
        SetEvent(done);
    }
}

static HANDLE timer;
static HANDLE queue;

static void timer_case(const char *name, HANDLE in, DWORD due, DWORD period, DWORD flags, DWORD times) {
    BOOL ok;
    count = 0;
    goal = times;
    timer = (HANDLE)0x5555u;
    SetLastError(MARK);
    ok = CreateTimerQueueTimer(&timer, in, ticks, (LPVOID)0x2222u, due, period, flags);
    say(name, ok);
    if (!ok) {
        put(name);
        line(".handle", (DWORD)timer);
        return;
    }
    waited(name, done, SOON);
    noted(name);
    SetLastError(MARK);
    say(name, DeleteTimerQueueTimer(in, timer, INVALID_HANDLE_VALUE));
}

static void WINAPI blocks(LPVOID parameter, BOOL timed_out) {
    (void)parameter;
    (void)timed_out;
    SetEvent(entered);
    WaitForSingleObject(gate, SOON);
    count++;
}

static void WINAPI deletes_itself(LPVOID parameter, BOOL timed_out) {
    (void)timed_out;
    WaitForSingleObject(gate, SOON);
    SetLastError(MARK);
    last_parameter = (DWORD)DeleteTimerQueueTimer(queue, *(HANDLE *)parameter, NULL);
    last_error = GetLastError();
    SetEvent(done);
}

static void timing(void) {
    HANDLE finished = event(FALSE);
    SetLastError(MARK);
    queue = CreateTimerQueue();
    say("queue", queue != NULL);
    timer_case("timer.once", queue, 1, 0, 0, 1);
    timer_case("timer.zero", queue, 0, 0, 0, 1);
    timer_case("timer.repeat", queue, 1, 5, 0, 3);
    timer_case("timer.default_queue", NULL, 1, 0, 0, 1);
    timer_case("timer.in_timer_thread", queue, 1, 5, EXECUTE_IN_TIMER_THREAD, 3);
    timer_case("timer.only_once", queue, 1, 0, EXECUTE_ONLY_ONCE, 1);
    timer_case("timer.only_once.period", queue, 1, 5, EXECUTE_ONLY_ONCE, 1);
    timer_case("timer.long", queue, 1, 0, EXECUTE_LONG_FUNCTION, 1);

    /* 期限の来ないタイマーを変え、変えた期限で動くか。 */
    count = 0;
    goal = 1;
    CreateTimerQueueTimer(&timer, queue, ticks, (LPVOID)0x3333u, 0xFFFFFFFEu, 0, 0);
    SetLastError(MARK);
    say("change.sooner", ChangeTimerQueueTimer(queue, timer, 1, 0));
    waited("change.sooner", done, SOON);
    noted("change.sooner");
    /* もう動いた一度きりのタイマーを変える。 */
    count = 0;
    SetLastError(MARK);
    say("change.expired", ChangeTimerQueueTimer(queue, timer, 1, 0));
    waited("change.expired", done, QUIET);
    SetLastError(MARK);
    say("delete.expired", DeleteTimerQueueTimer(queue, timer, NULL));

    /* 動かないまま消す。 */
    count = 0;
    CreateTimerQueueTimer(&timer, queue, ticks, NULL, 0xFFFFFFFEu, 0, 0);
    SetLastError(MARK);
    say("delete.idle", DeleteTimerQueueTimer(queue, timer, NULL));
    CreateTimerQueueTimer(&timer, queue, ticks, NULL, 0xFFFFFFFEu, 0, 0);
    SetLastError(MARK);
    say("delete.idle.event", DeleteTimerQueueTimer(queue, timer, finished));
    waited("delete.idle.event", finished, SOON);
    CreateTimerQueueTimer(&timer, queue, ticks, NULL, 0xFFFFFFFEu, 0, 0);
    SetLastError(MARK);
    say("delete.idle.wait", DeleteTimerQueueTimer(queue, timer, INVALID_HANDLE_VALUE));
    line("delete.idle.count", (DWORD)count);

    /* 関数が動いている間に消す。 */
    ResetEvent(gate);
    CreateTimerQueueTimer(&timer, queue, blocks, NULL, 1, 0, 0);
    WaitForSingleObject(entered, SOON);
    SetLastError(MARK);
    say("delete.busy", DeleteTimerQueueTimer(queue, timer, finished));
    waited("delete.busy.before", finished, QUIET);
    SetEvent(gate);
    waited("delete.busy.after", finished, SOON);
    line("delete.busy.count", (DWORD)count);

    /* 関数の中から自分を消す。 */
    ResetEvent(gate);
    CreateTimerQueueTimer(&timer, queue, deletes_itself, &timer, 1, 0, 0);
    SetEvent(gate);
    waited("delete.inside", done, SOON);
    line("delete.inside.returned", last_parameter);
    line("delete.inside.error", last_error);

    SetLastError(MARK);
    say("delete.null", DeleteTimerQueueTimer(queue, NULL, NULL));

    /* 置き場を消すと残りのタイマーも消える。 */
    count = 0;
    CreateTimerQueueTimer(&timer, queue, ticks, NULL, 100, 0, 0);
    SetLastError(MARK);
    say("queue.delete.event", DeleteTimerQueueEx(queue, finished));
    waited("queue.delete.event", finished, SOON);
    waited("queue.delete.quiet", done, QUIET);
    line("queue.delete.count", (DWORD)count);
    queue = CreateTimerQueue();
    SetLastError(MARK);
    say("queue.delete.wait", DeleteTimerQueueEx(queue, INVALID_HANDLE_VALUE));
    queue = CreateTimerQueue();
    SetLastError(MARK);
    say("queue.delete.none", DeleteTimerQueueEx(queue, NULL));
    SetLastError(MARK);
    say("queue.delete.null", DeleteTimerQueueEx(NULL, NULL));
    CloseHandle(finished);
}

/* 待ちの登録。 */
static void waiting(void) {
    HANDLE object = event(FALSE);
    HANDLE manual = event(TRUE);
    HANDLE finished = event(FALSE);
    HANDLE wait = (HANDLE)0x5555u;

    count = 0;
    goal = 1;
    SetLastError(MARK);
    say("wait.register", RegisterWaitForSingleObject(&wait, object, ticks, (LPVOID)0x4444u, INFINITE, 0));
    waited("wait.quiet", done, QUIET);
    SetEvent(object);
    waited("wait.signal", done, SOON);
    noted("wait.signal");
    goal = 2;
    SetEvent(object);
    waited("wait.again", done, SOON);
    line("wait.again.count", (DWORD)count);
    SetLastError(MARK);
    say("wait.unregister.wait", UnregisterWaitEx(wait, INVALID_HANDLE_VALUE));
    SetEvent(object);
    waited("wait.after", done, QUIET);
    waited("wait.after.object", object, 0);

    /* 一度きり。 */
    count = 0;
    goal = 1;
    RegisterWaitForSingleObject(&wait, object, ticks, (LPVOID)0x4445u, INFINITE, EXECUTE_ONLY_ONCE);
    SetEvent(object);
    waited("wait.once", done, SOON);
    goal = 2;
    SetEvent(object);
    waited("wait.once.again", done, QUIET);
    waited("wait.once.object", object, 0);
    SetLastError(MARK);
    say("wait.once.unregister", UnregisterWaitEx(wait, finished));
    waited("wait.once.unregister", finished, SOON);

    /* 時間切れ。 */
    count = 0;
    goal = 2;
    RegisterWaitForSingleObject(&wait, object, ticks, (LPVOID)0x4446u, 5, 0);
    waited("wait.timeout", done, SOON);
    noted("wait.timeout");
    SetLastError(MARK);
    say("wait.timeout.unregister", UnregisterWaitEx(wait, INVALID_HANDLE_VALUE));

    /* 手動のイベントは、合図のままなら一度きりの登録で一度だけ。 */
    count = 0;
    goal = 1;
    SetEvent(manual);
    RegisterWaitForSingleObject(&wait, manual, ticks, (LPVOID)0x4447u, INFINITE, EXECUTE_ONLY_ONCE);
    waited("wait.manual", done, SOON);
    noted("wait.manual");
    UnregisterWaitEx(wait, INVALID_HANDLE_VALUE);

    /* 待つスレッドの上で動かす。 */
    count = 0;
    RegisterWaitForSingleObject(&wait, object, ticks, (LPVOID)0x4448u, INFINITE, EXECUTE_IN_WAIT_THREAD);
    SetEvent(object);
    waited("wait.in_wait_thread", done, SOON);
    noted("wait.in_wait_thread");
    SetLastError(MARK);
    say("wait.in_wait_thread.unregister", UnregisterWaitEx(wait, INVALID_HANDLE_VALUE));

    /* 動かないまま、待たずに外す。 */
    RegisterWaitForSingleObject(&wait, object, ticks, NULL, INFINITE, 0);
    SetLastError(MARK);
    say("wait.idle.unregister", UnregisterWait(wait));
    RegisterWaitForSingleObject(&wait, object, ticks, NULL, INFINITE, 0);
    SetLastError(MARK);
    say("wait.idle.unregister.null", UnregisterWaitEx(wait, NULL));
    SetLastError(MARK);
    say("wait.null", UnregisterWait(NULL));
    SetLastError(MARK);
    say("wait.null.ex", UnregisterWaitEx(NULL, INVALID_HANDLE_VALUE));
    CloseHandle(object);
    CloseHandle(manual);
    CloseHandle(finished);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    main_thread = GetCurrentThreadId();
    done = event(FALSE);
    entered = event(FALSE);
    gate = event(TRUE);
    put("pool: start\r\n");
    working();
    timing();
    waiting();
    put("pool: end\r\n");
    ExitProcess(42);
}
