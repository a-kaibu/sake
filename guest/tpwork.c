/*
 * 新しい形のスレッドの置き場の仕事 (kernel32 の CreateThreadpoolWork・SubmitThreadpoolWork・
 * WaitForThreadpoolWorkCallbacks・CloseThreadpoolWork) と、自分の置き場 (CreateThreadpool・
 * SetThreadpoolThreadMaximum・SetThreadpoolThreadMinimum・CloseThreadpool) の縦断シナリオ。
 *
 * - 作る答え、環境の版と欄の受け入れ、関数へ渡る値。
 * - 何度も頼んだ仕事の数と重なり、待つことと取り消すこと、動いている間に閉じること。
 * - 一つのスレッドだけの置き場で動く順と、優先の順。
 *
 * 順は全てイベントで揃え、時刻とスレッドの番号は書かない。
 */
#include "tp.h"

static HANDLE pool;
static LPVOID seen_context;
static HANDLE seen_work;
static BOOL seen_instance;
static DWORD goal;

static void WINAPI notes(HANDLE instance, LPVOID parameter, HANDLE work) {
    seen_context = parameter;
    seen_work = work;
    seen_instance = instance != NULL;
    if ((DWORD)__sync_add_and_fetch(&count, 1) == goal) {
        SetEvent(done);
    }
}

static void WINAPI blocks(HANDLE instance, LPVOID parameter, HANDLE work) {
    (void)instance;
    (void)parameter;
    (void)work;
    SetEvent(entered);
    WaitForSingleObject(gate, 4 * SOON);
    __sync_add_and_fetch(&count, 1);
}

static HANDLE made(const char *name, Worker function, Environ *environ_at) {
    HANDLE work;
    SetLastError(MARK);
    work = CreateThreadpoolWork(function, (LPVOID)0x1111u, environ_at);
    say(name, work != NULL);
    return work;
}

/* 環境 `environ_at` で作り、作れれば一度動かして閉じる。 */
static void once(const char *name, Environ *environ_at) {
    HANDLE work = made(name, notes, environ_at);
    if (!work) {
        return;
    }
    count = 0;
    goal = 1;
    seen_context = NULL;
    SetLastError(MARK);
    SubmitThreadpoolWork(work);
    line("  submit.error", GetLastError());
    waited("  done", done, SOON);
    SetLastError(MARK);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("  wait.error", GetLastError());
    line("  context", (DWORD)seen_context);
    line("  work", seen_work == work);
    line("  instance", (DWORD)seen_instance);
    SetLastError(MARK);
    CloseThreadpoolWork(work);
    line("  close.error", GetLastError());
}

static void creating(void) {
    Environ given = environ();
    once("work.plain", NULL);
    once("work.v3", &given);
    given.version = 1u;
    given.priority = 77u;
    given.size = 0;
    once("work.v1", &given);
    given = environ();
    given.version = 0;
    once("work.v0", &given);
    given.version = 2u;
    once("work.v2", &given);
    given.version = 4u;
    once("work.v4", &given);
    given.priority = 3u;
    once("work.v4.priority3", &given);
    given.version = 2u;
    once("work.v2.priority3", &given);
    given.version = 0;
    once("work.v0.priority3", &given);
    given = environ();
    given.priority = 0;
    once("work.high", &given);
    given.priority = 2u;
    once("work.low", &given);
    given.priority = 3u;
    once("work.priority3", &given);
    given = environ();
    given.size = 0;
    once("work.size0", &given);
    given = environ();
    given.flags = 1u;
    once("work.long", &given);
    given.flags = 2u;
    once("work.persistent", &given);
}

static DWORD flags;

static void flagged(void) {
    Environ given = environ();
    given.flags = flags;
    say("  work.flags", CreateThreadpoolWork(notes, NULL, &given) != NULL);
}

static void no_function(void) {
    CreateThreadpoolWork(NULL, NULL, NULL);
}

/* 同じ仕事を何度も頼む。 */
static void repeating(void) {
    HANDLE work = made("many", notes, NULL);
    DWORD i;
    count = 0;
    goal = 10;
    for (i = 0; i < goal; i++) {
        SubmitThreadpoolWork(work);
    }
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("many.count", (DWORD)count);
    waited("many", done, 0);
    CloseThreadpoolWork(work);
    /* 一つの仕事が、同時に重なって動く。 */
    ResetEvent(gate);
    count = 0;
    work = made("overlap", blocks, NULL);
    SubmitThreadpoolWork(work);
    waited("overlap.first", entered, SOON);
    SubmitThreadpoolWork(work);
    waited("overlap.second", entered, SOON);
    SetEvent(gate);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("overlap.count", (DWORD)count);
    /* 待った後も、もう一度頼める。 */
    SubmitThreadpoolWork(work);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("overlap.again", (DWORD)count);
    WaitForSingleObject(entered, SOON);
    CloseThreadpoolWork(work);
}

static Environ in_pool(void) {
    Environ given = environ();
    given.pool = pool;
    return given;
}

/* 一つのスレッドの置き場で、一つ目が止まっている間に頼んだ残りの扱い。 */
static void cancelling(void) {
    Environ given = in_pool();
    HANDLE work = made("cancel", blocks, &given);
    HANDLE other = made("cancel.other", notes, &given);
    DWORD i;
    ResetEvent(gate);
    count = 0;
    goal = 1000;
    for (i = 0; i < 3; i++) {
        SubmitThreadpoolWork(work);
    }
    waited("cancel.first", entered, SOON);
    waited("cancel.second", entered, QUIET);
    SubmitThreadpoolWork(other);
    /* 始まっていない仕事だけの物は、すぐに取り消し終わる。 */
    WaitForThreadpoolWorkCallbacks(other, TRUE);
    line("cancel.other.count", (DWORD)count);
    SetEvent(gate);
    WaitForThreadpoolWorkCallbacks(work, TRUE);
    put(count <= 3 ? "cancel.bounded\r\n" : "cancel.unbounded\r\n");
    WaitForSingleObject(entered, 0);
    /* 動いている間に閉じる: 頼んだ分は全て動く。 */
    ResetEvent(gate);
    count = 0;
    SubmitThreadpoolWork(work);
    waited("close.first", entered, SOON);
    goal = 4;
    SubmitThreadpoolWork(work);
    for (i = 0; i < 2; i++) {
        SubmitThreadpoolWork(other);
    }
    SetLastError(MARK);
    CloseThreadpoolWork(work);
    CloseThreadpoolWork(other);
    line("close.error", GetLastError());
    line("close.count.before", (DWORD)count);
    SetEvent(gate);
    waited("close.done", done, SOON);
    line("close.count.after", (DWORD)count);
    WaitForSingleObject(entered, 0);
}

static char order[16];

IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);

/* The arrival signals in the sizing measurement must be counted, not
 * coalesced like signals to an already-set auto-reset event. */
static void WINAPI counted_blocks(HANDLE instance, LPVOID parameter, HANDLE work) {
    (void)instance;
    (void)work;
    if (!ReleaseSemaphore((HANDLE)parameter, 1, NULL)) {
        ExitProcess(43);
    }
    WaitForSingleObject(gate, 4 * SOON);
    __sync_add_and_fetch(&count, 1);
}

static void WINAPI writes(HANDLE instance, LPVOID parameter, HANDLE work) {
    (void)instance;
    (void)work;
    order[count++] = (char)(DWORD)parameter;
    if ((DWORD)count == goal) {
        SetEvent(done);
    }
}

/* 一つのスレッドの置き場で、頼んだ順と優先の順。 */
static void ordering(void) {
    static const DWORD priorities[6] = {2u, 1u, 0, 2u, 1u, 0};
    HANDLE works[6];
    Environ given = in_pool();
    HANDLE plug = made("order.plug", blocks, &given);
    DWORD i;
    ResetEvent(gate);
    SubmitThreadpoolWork(plug);
    waited("order.plugged", entered, SOON);
    goal = 7;
    for (i = 0; i < 6; i++) {
        given.priority = priorities[i];
        works[i] = CreateThreadpoolWork(writes, (LPVOID)('a' + i), &given);
        SubmitThreadpoolWork(works[i]);
    }
    count = 0;
    order[0] = '*';
    SetEvent(gate);
    waited("order.done", done, SOON);
    order[7] = 0;
    put("order=");
    put(order);
    put("\r\n");
    for (i = 0; i < 6; i++) {
        WaitForThreadpoolWorkCallbacks(works[i], FALSE);
        CloseThreadpoolWork(works[i]);
    }
    WaitForThreadpoolWorkCallbacks(plug, FALSE);
    CloseThreadpoolWork(plug);
}

/* 置き場のスレッドの数。 */
static void sizing(void) {
    Environ given;
    HANDLE work;
    SetLastError(MARK);
    SetThreadpoolThreadMaximum(pool, 2);
    line("most.error", GetLastError());
    given = in_pool();
    work = made("two", blocks, &given);
    ResetEvent(gate);
    count = 0;
    SubmitThreadpoolWork(work);
    SubmitThreadpoolWork(work);
    SubmitThreadpoolWork(work);
    waited("two.first", entered, SOON);
    waited("two.second", entered, SOON);
    waited("two.third", entered, QUIET);
    /* 上限を上げると、残りも動く。 */
    SetThreadpoolThreadMaximum(pool, 3);
    waited("three.third", entered, SOON);
    SetEvent(gate);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("three.count", (DWORD)count);
    SetLastError(MARK);
    say("least.2", SetThreadpoolThreadMinimum(pool, 2));
    SetLastError(MARK);
    say("least.5", SetThreadpoolThreadMinimum(pool, 5));
    CloseThreadpoolWork(work);
}

/* 自分の置き場 `pool` に四つ頼み、同時に動く数を書く。`expected` 個までは長く待ち (スレッドを作るのが遅れることがある)、それより多く動かないことを
 * 短く待って確かめる。 */
static void together(const char *name, DWORD expected) {
    Environ given = in_pool();
    HANDLE arrivals = CreateSemaphoreA(NULL, 0, 4, NULL);
    HANDLE work = CreateThreadpoolWork(counted_blocks, (LPVOID)arrivals, &given);
    DWORD i;
    DWORD ran = 0;
    if (!arrivals || !work) {
        ExitProcess(44);
    }
    ResetEvent(gate);
    count = 0;
    for (i = 0; i < 4; i++) {
        SubmitThreadpoolWork(work);
    }
    while (WaitForSingleObject(arrivals, ran < expected ? SOON : QUIET) == 0) {
        ran++;
    }
    line(name, ran);
    SetEvent(gate);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    while (WaitForSingleObject(entered, 0) == 0) {
    }
    CloseThreadpoolWork(work);
    CloseHandle(arrivals);
}

/* 下限と上限が食い違うとき。 */
static void bounding(void) {
    pool = CreateThreadpool(NULL);
    SetThreadpoolThreadMaximum(pool, 1);
    together("bound.most1", 1);
    SetLastError(MARK);
    say("bound.least3", SetThreadpoolThreadMinimum(pool, 3));
    together("bound.least3.after_most1", 3);
    SetThreadpoolThreadMaximum(pool, 2);
    together("bound.most2.after_least3", 3);
    SetLastError(MARK);
    say("bound.least0", SetThreadpoolThreadMinimum(pool, 0));
    together("bound.least0", 2);
    CloseThreadpool(pool);
}

/* 止まっている一つの後に頼んだ順。同じ仕事を続けて頼むと、一つずつ並ぶか、まとまるか。 */
static void interleaving(void) {
    Environ given;
    HANDLE plug;
    HANDLE first;
    HANDLE second;
    pool = CreateThreadpool(NULL);
    SetThreadpoolThreadMaximum(pool, 1);
    given = in_pool();
    plug = CreateThreadpoolWork(blocks, NULL, &given);
    first = CreateThreadpoolWork(writes, (LPVOID)'a', &given);
    second = CreateThreadpoolWork(writes, (LPVOID)'b', &given);
    ResetEvent(gate);
    SubmitThreadpoolWork(plug);
    waited("mixed.plugged", entered, SOON);
    goal = 7;
    SubmitThreadpoolWork(first);
    SubmitThreadpoolWork(first);
    SubmitThreadpoolWork(second);
    SubmitThreadpoolWork(first);
    SubmitThreadpoolWork(second);
    SubmitThreadpoolWork(second);
    count = 0;
    SetEvent(gate);
    waited("mixed.done", done, SOON);
    order[7] = 0;
    put("mixed=");
    put(order);
    put("\r\n");
    CloseThreadpoolWork(plug);
    CloseThreadpoolWork(first);
    CloseThreadpoolWork(second);
    CloseThreadpool(pool);
}

/* 置き場を閉じた後: 動いているもの、閉じる前に頼んで始まっていないもの、閉じた後に頼むもの。 */
static void closing(void) {
    Environ given;
    HANDLE work;
    HANDLE queued;
    pool = CreateThreadpool(NULL);
    SetThreadpoolThreadMaximum(pool, 1);
    given = in_pool();
    work = CreateThreadpoolWork(blocks, NULL, &given);
    queued = CreateThreadpoolWork(notes, NULL, &given);
    ResetEvent(gate);
    count = 0;
    goal = 2;
    SubmitThreadpoolWork(work);
    waited("closed.entered", entered, SOON);
    SubmitThreadpoolWork(queued);
    SetLastError(MARK);
    CloseThreadpool(pool);
    line("closed.error", GetLastError());
    SetEvent(gate);
    waited("closed.queued", done, SOON);
    line("closed.count", (DWORD)count);
    goal = 3;
    SubmitThreadpoolWork(queued);
    waited("closed.later", done, QUIET);
    pool = CreateThreadpool(NULL);
    given = in_pool();
    work = CreateThreadpoolWork(notes, NULL, &given);
    CloseThreadpool(pool);
    count = 0;
    goal = 1;
    SubmitThreadpoolWork(work);
    waited("closed.fresh", done, QUIET);
}

static void refused_pool(void) {
    CreateThreadpool((LPVOID)1u);
}

static void null_submit(void) {
    SubmitThreadpoolWork(NULL);
}

static void null_wait(void) {
    WaitForThreadpoolWorkCallbacks(NULL, FALSE);
}

static void null_close(void) {
    CloseThreadpoolWork(NULL);
}

static void null_pool(void) {
    CloseThreadpool(NULL);
}

static void null_most(void) {
    SetThreadpoolThreadMaximum(NULL, 1);
}

static void null_least(void) {
    say("  null.least", SetThreadpoolThreadMinimum(NULL, 1));
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start();
    creating();
    repeating();
    SetLastError(MARK);
    pool = CreateThreadpool(NULL);
    say("pool", pool != NULL);
    SetLastError(MARK);
    SetThreadpoolThreadMaximum(pool, 1);
    line("pool.most.error", GetLastError());
    cancelling();
    ordering();
    sizing();
    bounding();
    interleaving();
    closing();
    flags = 3u;
    raising("work.flags3", flagged);
    flags = 4u;
    raising("work.flags4", flagged);
    flags = 0x80000000u;
    raising("work.flags80000000", flagged);
    raising("work.no_function", no_function);
    raising("reserved.pool", refused_pool);
    raising("null.submit", null_submit);
    raising("null.wait", null_wait);
    raising("null.close", null_close);
    raising("null.pool", null_pool);
    raising("null.most", null_most);
    raising("null.least", null_least);
    ExitProcess(42);
}
