/*
 * 新しい形のスレッドの置き場のタイマー (kernel32 の CreateThreadpoolTimer・SetThreadpoolTimer・SetThreadpoolTimerEx・
 * IsThreadpoolTimerSet・WaitForThreadpoolTimerCallbacks・CloseThreadpoolTimer) と待ち (CreateThreadpoolWait・
 * SetThreadpoolWait・SetThreadpoolWaitEx・WaitForThreadpoolWaitCallbacks・CloseThreadpoolWait) の縦断シナリオ。
 *
 * 順は全てイベントで揃え、時刻とスレッドの番号は書かない。
 */
#include "tp.h"

#define MILLI (-10000ll)

static HANDLE timer;
static HANDLE wait;
static HANDLE object;
static LPVOID seen_context;
static HANDLE seen_self;
static DWORD seen_result;
static DWORD goal;
static volatile LONG running;
static volatile LONG most;

static void counts(void) {
    if ((DWORD)__sync_add_and_fetch(&count, 1) == goal) {
        SetEvent(done);
    }
}

static void WINAPI ticks(HANDLE instance, LPVOID parameter, HANDLE self) {
    (void)instance;
    seen_context = parameter;
    seen_self = self;
    counts();
}

static void WINAPI blocks(HANDLE instance, LPVOID parameter, HANDLE self) {
    (void)instance;
    (void)parameter;
    (void)self;
    SetEvent(entered);
    WaitForSingleObject(gate, 4 * SOON);
    __sync_add_and_fetch(&count, 1);
}

static BOOL set(long long due, DWORD period) {
    SetLastError(MARK);
    return SetThreadpoolTimerEx(timer, &due, period, 0);
}

static void is_set(const char *name) {
    SetLastError(MARK);
    say(name, IsThreadpoolTimerSet(timer));
}

static void ticking(const char *name, long long due, DWORD period, DWORD times) {
    count = 0;
    goal = times;
    say(name, set(due, period));
    waited(name, done, SOON);
    SetLastError(MARK);
    say(name, SetThreadpoolTimerEx(timer, NULL, 0, 0));
    WaitForThreadpoolTimerCallbacks(timer, TRUE);
    is_set("  after.set");
    WaitForSingleObject(done, 0);
}

static void timing(void) {
    long long due;
    long long clock;
    SetLastError(MARK);
    timer = CreateThreadpoolTimer(ticks, (LPVOID)0x5151u, NULL);
    say("timer", timer != NULL);
    is_set("timer.fresh");
    /* 期限は、負なら今からの長さ、正なら時刻、0 はすぐ。 */
    count = 0;
    goal = 1;
    due = MILLI;
    SetLastError(MARK);
    SetThreadpoolTimer(timer, &due, 0, 0);
    line("timer.set.error", GetLastError());
    waited("timer.set", done, SOON);
    WaitForThreadpoolTimerCallbacks(timer, FALSE);
    line("timer.context", (DWORD)seen_context);
    line("timer.self", seen_self == timer);
    is_set("timer.expired");
    ticking("timer.zero", 0, 0, 1);
    ticking("timer.past", 1, 0, 1);
    GetSystemTimeAsFileTime((unsigned long long *)&clock);
    ticking("timer.absolute", clock + 200000, 0, 1);
    ticking("timer.repeat", MILLI, 5, 3);
    ticking("timer.zero.repeat", 0, 5, 3);
    /* 遠い期限を置いたまま、変えて、取り消す。 */
    say("far", set(MILLI * 1000000, 0));
    is_set("far.set");
    say("far.again", set(MILLI * 2000000, 0));
    count = 0;
    WaitForThreadpoolTimerCallbacks(timer, TRUE);
    is_set("far.waited");
    SetLastError(MARK);
    SetThreadpoolTimer(timer, NULL, 0, 0);
    line("far.cancel.error", GetLastError());
    is_set("far.cancelled");
    SetLastError(MARK);
    say("far.cancel.again", SetThreadpoolTimerEx(timer, NULL, 0, 0));
    goal = 1;
    set(MILLI * 1000000, 0);
    say("sooner", set(MILLI, 0));
    waited("sooner", done, SOON);
    line("sooner.count", (DWORD)count);
    /* 期限を置いたまま閉じる。 */
    count = 0;
    set(MILLI * 50, 0);
    SetLastError(MARK);
    CloseThreadpoolTimer(timer);
    line("close.error", GetLastError());
    waited("close.quiet", done, QUIET);
    line("close.count", (DWORD)count);
}

static void WINAPI crowds(HANDLE instance, LPVOID parameter, HANDLE self) {
    LONG now = __sync_add_and_fetch(&running, 1);
    (void)instance;
    (void)parameter;
    (void)self;
    if (now > most) {
        most = now;
    }
    Sleep(30);
    __sync_sub_and_fetch(&running, 1);
    counts();
}

/* 前の関数が終わらないうちに来た次の期限。 */
static void overlapping(void) {
    timer = CreateThreadpoolTimer(crowds, NULL, NULL);
    count = 0;
    goal = 4;
    most = 0;
    set(MILLI, 5);
    waited("overlap", done, SOON);
    SetThreadpoolTimer(timer, NULL, 0, 0);
    WaitForThreadpoolTimerCallbacks(timer, TRUE);
    line("overlap.most_is_one", most == 1);
    CloseThreadpoolTimer(timer);
    /* 関数が止まっている間に置き直す。 */
    ResetEvent(gate);
    count = 0;
    timer = CreateThreadpoolTimer(blocks, NULL, NULL);
    set(MILLI, 0);
    waited("busy.first", entered, SOON);
    is_set("busy.set");
    say("busy.again", set(MILLI, 0));
    waited("busy.second", entered, QUIET);
    SetEvent(gate);
    WaitForThreadpoolTimerCallbacks(timer, FALSE);
    line("busy.count", (DWORD)count);
    CloseThreadpoolTimer(timer);
}

static void WINAPI woke(HANDLE instance, LPVOID parameter, HANDLE self, DWORD result) {
    (void)instance;
    seen_context = parameter;
    seen_self = self;
    seen_result = result;
    counts();
}

static void woken(const char *name) {
    waited(name, done, SOON);
    WaitForThreadpoolWaitCallbacks(wait, FALSE);
    line("  result", seen_result);
    line("  count", (DWORD)count);
    count = 0;
}

static void await(const char *name, HANDLE target, long long *due) {
    SetLastError(MARK);
    SetThreadpoolWait(wait, target, due);
    put(name);
    line(".error", GetLastError());
}

static void waiting(void) {
    long long due;
    long long clock;
    HANDLE manual;
    SetLastError(MARK);
    wait = CreateThreadpoolWait(woke, (LPVOID)0x6161u, NULL);
    say("wait", wait != NULL);
    object = event(FALSE);
    count = 0;
    goal = 1;
    await("wait.set", object, NULL);
    waited("wait.quiet", done, 50);
    SetEvent(object);
    woken("wait.signal");
    line("wait.context", (DWORD)seen_context);
    line("wait.self", seen_self == wait);
    /* 一度だけ動く。 */
    SetEvent(object);
    waited("wait.once", done, QUIET);
    waited("wait.once.object", object, 0);
    /* 合図された対象。 */
    SetEvent(object);
    await("wait.signalled", object, NULL);
    woken("wait.signalled");
    waited("wait.signalled.object", object, 0);
    /* 時間切れ。 */
    due = MILLI;
    await("wait.timeout", object, &due);
    woken("wait.timeout");
    due = 0;
    await("wait.zero", object, &due);
    woken("wait.zero");
    due = 0;
    SetEvent(object);
    await("wait.zero.signalled", object, &due);
    woken("wait.zero.signalled");
    waited("wait.zero.signalled.object", object, 0);
    GetSystemTimeAsFileTime((unsigned long long *)&clock);
    clock += 200000;
    await("wait.absolute", object, &clock);
    woken("wait.absolute");
    /* 取り消すと、合図を取らない。 */
    SetLastError(MARK);
    say("wait.ex.first", SetThreadpoolWaitEx(wait, object, NULL, NULL));
    SetLastError(MARK);
    say("wait.ex.second", SetThreadpoolWaitEx(wait, object, NULL, NULL));
    SetLastError(MARK);
    say("wait.ex.cancel", SetThreadpoolWaitEx(wait, NULL, NULL, NULL));
    SetLastError(MARK);
    say("wait.ex.again", SetThreadpoolWaitEx(wait, NULL, NULL, NULL));
    SetEvent(object);
    waited("wait.cancelled", done, QUIET);
    waited("wait.cancelled.object", object, 0);
    /* 別の対象へ移す。 */
    manual = event(TRUE);
    await("wait.moved", object, NULL);
    await("wait.moved.to", manual, NULL);
    SetEvent(object);
    waited("wait.moved.old", done, QUIET);
    SetEvent(manual);
    woken("wait.moved.new");
    waited("wait.moved.object", object, 0);
    CloseHandle(manual);
    /* 置いたまま閉じる。 */
    await("wait.close", object, NULL);
    SetLastError(MARK);
    CloseThreadpoolWait(wait);
    line("wait.close.error", GetLastError());
    SetEvent(object);
    waited("wait.close.quiet", done, QUIET);
    waited("wait.close.object", object, 0);
}

/* 待っている間に、もう一度同じ対象を待つ (関数の中から)。 */
static void WINAPI rearms(HANDLE instance, LPVOID parameter, HANDLE self, DWORD result) {
    (void)instance;
    (void)parameter;
    (void)result;
    if ((DWORD)(count + 1) < goal) {
        SetThreadpoolWait(self, object, NULL);
        SetEvent(object);
    }
    counts();
}

static void again(void) {
    count = 0;
    goal = 4;
    wait = CreateThreadpoolWait(rearms, NULL, NULL);
    SetThreadpoolWait(wait, object, NULL);
    SetEvent(object);
    waited("again", done, SOON);
    WaitForThreadpoolWaitCallbacks(wait, FALSE);
    line("again.count", (DWORD)count);
    CloseThreadpoolWait(wait);
}

/* 一つのスレッドの置き場がふさがっている間に、二度済んだ待ち。それぞれの答え。 */
static DWORD results[4];

static void WINAPI records(HANDLE instance, LPVOID parameter, HANDLE self, DWORD result) {
    (void)instance;
    (void)parameter;
    (void)self;
    results[count & 3] = result;
    counts();
}

static void queued(void) {
    Environ given = environ();
    HANDLE pool = CreateThreadpool(NULL);
    HANDLE plug;
    long long due = MILLI;
    SetThreadpoolThreadMaximum(pool, 1);
    given.pool = pool;
    plug = CreateThreadpoolTimer(blocks, NULL, &given);
    ResetEvent(gate);
    SetThreadpoolTimer(plug, &due, 0, 0);
    waited("queued.plugged", entered, SOON);
    wait = CreateThreadpoolWait(records, NULL, &given);
    SetEvent(object);
    SetThreadpoolWait(wait, object, NULL);
    Sleep(QUIET);
    say("queued.again", SetThreadpoolWaitEx(wait, object, &due, NULL));
    Sleep(QUIET);
    count = 0;
    goal = 3;
    SetEvent(gate);
    waited("queued.done", done, QUIET);
    line("queued.count", (DWORD)count);
    line("queued.result1", results[1]);
    line("queued.result2", results[2]);
    /* 取り消して待つと、置いた対象も期限も外れるか。 */
    WaitForSingleObject(object, 0);
    count = 0;
    goal = 1;
    SetThreadpoolWait(wait, object, NULL);
    WaitForThreadpoolWaitCallbacks(wait, FALSE);
    SetEvent(object);
    waited("waited.kept", done, QUIET);
    SetThreadpoolWait(wait, object, NULL);
    count = 0;
    WaitForThreadpoolWaitCallbacks(wait, TRUE);
    SetEvent(object);
    waited("waited.cancelled", done, QUIET);
    waited("waited.cancelled.object", object, 0);
    CloseThreadpoolWait(wait);
    CloseThreadpoolTimer(plug);
    timer = CreateThreadpoolTimer(ticks, NULL, NULL);
    count = 0;
    due = MILLI * 50;
    SetThreadpoolTimer(timer, &due, 0, 0);
    WaitForThreadpoolTimerCallbacks(timer, FALSE);
    is_set("timer.kept");
    waited("timer.kept", done, SOON);
    CloseThreadpoolTimer(timer);
}

/* 組で片付けるタイマーと待ち。 */
static volatile LONG cancelled;

static void WINAPI cancels(LPVOID parameter, LPVOID cleanup) {
    line("group.cancel", (DWORD)parameter);
    line("group.cleanup", (DWORD)cleanup);
    cancelled++;
}

static void grouped(BOOL cancel) {
    Environ given = environ();
    HANDLE group = CreateThreadpoolCleanupGroup();
    long long due = MILLI * 1000000;
    given.group = group;
    given.cancel = cancels;
    cancelled = 0;
    count = 0;
    goal = 1;
    timer = CreateThreadpoolTimer(ticks, (LPVOID)0xD1u, &given);
    SetThreadpoolTimer(timer, &due, 0, 0);
    wait = CreateThreadpoolWait(woke, (LPVOID)0xD2u, &given);
    SetThreadpoolWait(wait, object, NULL);
    SetLastError(MARK);
    CloseThreadpoolCleanupGroupMembers(group, cancel, (LPVOID)0xEEu);
    line("group.error", GetLastError());
    line("group.calls", (DWORD)cancelled);
    SetEvent(object);
    waited("group.quiet", done, QUIET);
    waited("group.object", object, 0);
    CloseThreadpoolCleanupGroup(group);
}

static void no_function(void) {
    CreateThreadpoolTimer(NULL, NULL, NULL);
}

static void no_wait_function(void) {
    CreateThreadpoolWait(NULL, NULL, NULL);
}

static void null_timer(void) {
    SetThreadpoolTimer(NULL, NULL, 0, 0);
}

static void null_timer_set(void) {
    say("  null.set", IsThreadpoolTimerSet(NULL));
}

static void null_timer_close(void) {
    CloseThreadpoolTimer(NULL);
}

static void null_await(void) {
    SetThreadpoolWait(NULL, NULL, NULL);
}

static void null_await_close(void) {
    CloseThreadpoolWait(NULL);
}

static void mutex_wait(void) {
    HANDLE mutex = CreateMutexA(NULL, FALSE, NULL);
    SetLastError(MARK);
    wait = CreateThreadpoolWait(woke, (LPVOID)0x7171u, NULL);
    SetThreadpoolWait(wait, mutex, NULL);
}

static void section_wait(void) {
    wait = CreateThreadpoolWait(woke, NULL, NULL);
    SetThreadpoolWait(wait, CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, 4u, 0, 4096u, NULL), NULL);
}

/* SYNCHRONIZE の権利の無いスレッドのハンドル (THREAD_QUERY_INFORMATION だけ)。 */
static void forbidden_wait(void) {
    wait = CreateThreadpoolWait(woke, NULL, NULL);
    SetThreadpoolWait(wait, OpenThread(0x40u, FALSE, GetCurrentThreadId()), NULL);
}

static void bad_wait(void) {
    wait = CreateThreadpoolWait(woke, NULL, NULL);
    SetThreadpoolWait(wait, (HANDLE)0x7FF0u, NULL);
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start();
    timing();
    overlapping();
    waiting();
    again();
    queued();
    put("group.wait\r\n");
    grouped(FALSE);
    put("group.cancel\r\n");
    grouped(TRUE);
    raising("no_function", no_function);
    raising("no_wait_function", no_wait_function);
    raising("null.timer", null_timer);
    raising("null.timer.set", null_timer_set);
    raising("null.timer.close", null_timer_close);
    raising("null.wait", null_await);
    raising("null.wait.close", null_await_close);
    raising("wait.bad", bad_wait);
    raising("wait.section", section_wait);
    raising("wait.forbidden", forbidden_wait);
    raising("wait.mutex", mutex_wait);
    line("wait.mutex.self", raised_info[2] == (DWORD)wait);
    line("wait.mutex.function", raised_info[4] == (DWORD)woke);
    line("wait.mutex.context", raised_info[3]);
    ExitProcess(42);
}
