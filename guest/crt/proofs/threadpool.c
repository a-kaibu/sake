/*
 * guest/crt/threadpool.c の関数の証明 (CBMC。`sake-ci kani` が動かす)。ビルドする
 * DLL と同じ本体を取り込む。例外を上げる関数は、番号を覚えて戻る (続けられる例外を、ハンドラが続けたとき)。
 */
#include "lane.h"

#include "../threadpool.c"

/* 眠る間に関数を終える物。 */
static Object *busy;
static DWORD raised;
static DWORD raises;
static LONGLONG wall;
static DWORD refusal;
/* 戻った後にしたことの、した順。 */
static DWORD steps;

static BOOL other_start(THREAD_START start) {
    return start == dispatch;
}

static void others_finish(void) {
    busy->running--;
    settle_object(busy);
}

void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments) {
    __CPROVER_assert((code == STATUS_INVALID_PARAMETER && !flags && !count && !arguments) || (code == STATUS_THREADPOOL_HANDLE_EXCEPTION && flags == EXCEPTION_NONCONTINUABLE && count == 5u && arguments), "二つの例外だけを上げる");
    __CPROVER_assert(!locked, "例外を錠の外で上げる");
    raised = code;
    raises++;
    /* 続けられない例外からは戻らない。 */
    __CPROVER_assume(!flags);
}

void WINAPI GetSystemTimeAsFileTime(LONGLONG *time) {
    *time = wall;
}

DWORD WINAPI WaitRefusal(HANDLE object) {
    __CPROVER_assert(object != 0, "NULL の対象は尋ねない");
    return refusal;
}

BOOL WINAPI ReleaseMutex(HANDLE mutex) {
    __CPROVER_assert(mutex && steps++ == 1u, "錠の次に mutex を手放す");
    return TRUE;
}

BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, DWORD count, DWORD *previous) {
    (void)count;
    __CPROVER_assert(semaphore && !previous && steps++ == 2u, "mutex の次にセマフォを返す");
    return TRUE;
}

BOOL WINAPI FreeLibrary(HANDLE library) {
    __CPROVER_assert(library && !locked, "DLL は錠の外で放す");
    steps++;
    return TRUE;
}

BOOL WINAPI GetModuleHandleExW(DWORD flags, LPVOID address, HANDLE *library) {
    __CPROVER_assert(flags == GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS && address, "番地から DLL を引く");
    *library = (HANDLE)16u;
    return TRUE;
}

struct CRITICAL_SECTION {
    DWORD held;
};

void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section) {
    __CPROVER_assert(steps++ == 0, "初めにクリティカルセクションを出る");
    section->held--;
}

/* 塊は、型ごとの 0 の置き場から渡す (物だけは二つまで)。 */
static Object object_blocks[2];
static Answer answer_block;
static Lane lane_block;
static Group group_block;
static Watcher watcher_block;

LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size) {
    static DWORD objects;
    __CPROVER_assert(heap == (HANDLE)12u && flags == HEAP_ZERO_MEMORY, "0 で埋めた塊を取る");
    if (scarce && nondet_bool()) {
        error_word = nondet_dword();
        return 0;
    }
    allocated++;
    switch (size) {
    case sizeof(Object):
        __CPROVER_assert(objects < 2u, "物は二つまで");
        return &object_blocks[objects++];
    case sizeof(Answer):
        return &answer_block;
    case sizeof(Lane):
        return &lane_block;
    case sizeof(Group):
        return &group_block;
    default:
        __CPROVER_assert(size == sizeof(Watcher), "知っている型だけを取る");
        return &watcher_block;
    }
}

BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block) {
    __CPROVER_assert(heap == (HANDLE)12u && flags == 0 && block != 0, "取った塊を放す");
    released++;
    return TRUE;
}

static DWORD finals;
static DWORD cancels;
static LPVOID cancelled_with;

static void WINAPI finalizes(Instance *instance, LPVOID context) {
    (void)context;
    __CPROVER_assert(instance && !locked, "終わりの関数は錠の外で呼ぶ");
    finals++;
}

static void WINAPI cancel_function(LPVOID context, LPVOID cleanup) {
    (void)context;
    __CPROVER_assert(!locked && finals == cancels, "取り消しの関数を、その物の終わりの関数より先に、錠の外で呼ぶ");
    cancels++;
    cancelled_with = cleanup;
}

static void WINAPI simple_function(Instance *instance, LPVOID context) {
    (void)instance;
    (void)context;
}

static void WINAPI work_function(Instance *instance, LPVOID context, Object *object) {
    (void)instance;
    (void)context;
    (void)object;
}

/* どの置き場も指さない道の、先頭の仕事を動かす。 */
static void run_next(void) {
    Job *job;
    locked = 1;
    job = take_job(&common_lane);
    __CPROVER_assert(job && job->run == run_object, "物の仕事だけが並ぶ");
    run_object(job);
    locked = 0;
}

static DWORD told;

static void WINAPI wait_function(Instance *instance, LPVOID context, Object *object, DWORD result) {
    (void)instance;
    (void)context;
    (void)object;
    told = result;
}

/* 任意の版・フラグ・優先の環境。 */
static ENVIRON any_environ(void) {
    ENVIRON made = {0};
    made.version = nondet_dword();
    made.flags = nondet_dword();
    made.priority = nondet_dword();
    made.finalize = finalizes;
    return made;
}

/* 環境が断られる理由の答えと合っているか。受けられる環境なら真。 */
static BOOL judged(const ENVIRON *environ, BOOL made, DWORD before) {
    BOOL odd = (environ->flags & ~3u) != 0;
    BOOL late = environ->version > 1u && environ->priority > 2u;
    if (odd) {
        __CPROVER_assert(!made && raised == STATUS_INVALID_PARAMETER && raises == 1u, "知らないフラグは例外");
        return FALSE;
    }
    if (late) {
        __CPROVER_assert(!made && error_word == ERROR_INVALID_PARAMETER && !raises, "知らない優先は ERROR_INVALID_PARAMETER");
        return FALSE;
    }
    __CPROVER_assert(!raises, "受けられる環境で例外を上げない");
    __CPROVER_assert(made ? error_word == before : error_word == ERROR_NOT_ENOUGH_MEMORY, "成功なら最後のエラーを変えない");
    __CPROVER_assert(made || released == allocated, "失敗なら何も残さない");
    return made;
}

/* 範囲: 100 ナノ秒の数をミリ秒へ切り上げる割り算 (CBMC)。一つの桁は全ての余りと桁、桁の続け方は代表の値。 */
/* cbmc::proof unwind(5) */
void threadpool_millis(void) {
    DWORD before = nondet_dword();
    DWORD next = nondet_dword();
    DWORD rest = before;
    DWORD made;
    MILLIS units;
    __CPROVER_assume(before < 10000u && next < 0x10000u);
    made = digit(&rest, next);
    __CPROVER_assert(made < 0x10000u && rest < 10000u && made * 10000u + rest == before * 0x10000u + next, "どの桁も、余りを残して 16 ビットの商に割れる");
    units = 0x1234567890ull * 10000u;
    __CPROVER_assert(milliseconds_of(units) == 0x1234567890ull && milliseconds_of(units + 1u) == 0x1234567891ull && milliseconds_of(units - 1u) == 0x1234567890ull, "桁を続けて割り、端数を切り上げる");
    __CPROVER_assert(milliseconds_of(0) == 0 && milliseconds_of(1u) == 1u && milliseconds_of(~0ull) == ~0ull / 10000u + 1u, "両端");
}

/* 範囲: CreateThreadpoolWork (CBMC)。任意の版・フラグ・優先の環境、記憶とスレッドが取れない全ての場合。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
void threadpool_work_made(void) {
    DWORD before = begin();
    ENVIRON environ = any_environ();
    Object *work;
    scarce = TRUE;
    work = CreateThreadpoolWork(work_function, 0, &environ);
    __CPROVER_assert(!locked, "錠を手放して戻る");
    if (!judged(&environ, work != 0, before)) {
        return;
    }
    __CPROVER_assert(work->job.priority == (environ.version > 1u ? environ.priority : 1u) && work->lengthy == (environ.flags & 1u), "環境の優先と長さ");
    __CPROVER_assert(common_lane.users == 1u && !work->pending && !work->running, "どの置き場も指さない道に入る");
    SubmitThreadpoolWork(0);
    WaitForThreadpoolWorkCallbacks(0, TRUE);
    CloseThreadpoolWork(0);
    CreateThreadpoolWork(0, 0, 0);
    __CPROVER_assert(raises == 4u && raised == STATUS_INVALID_PARAMETER && error_word == ERROR_INVALID_PARAMETER, "NULL は例外");
}

/* 二回までの仕事を頼んだ物と、呼ぶ前の最後のエラー。 */
static Object *asked_work(DWORD times, DWORD before) {
    static const ENVIRON environ = {.version = 1u, .finalize = finalizes};
    Object *work = CreateThreadpoolWork(work_function, 0, &environ);
    if (times > 0) {
        SubmitThreadpoolWork(work);
    }
    if (times > 1u) {
        SubmitThreadpoolWork(work);
    }
    __CPROVER_assert(work->pending == times && common_lane.queued == (times != 0) && error_word == before, "道には一つだけ並び、回数を覚える");
    busy = work;
    return work;
}

/* 範囲: 二回までの仕事を頼み、取り消して待ち、閉じる (CBMC)。関数が動いているかの全ての場合。 */
/* cbmc::proof unwind(4) */
void threadpool_work_cancel(void) {
    DWORD before = begin();
    DWORD times = nondet_dword();
    Object *work;
    __CPROVER_assume(times <= 2u);
    work = asked_work(times, before);
    work->running = nondet_bool() ? 1u : 0u;
    WaitForThreadpoolWorkCallbacks(work, TRUE);
    __CPROVER_assert(!work->pending && !work->running && !common_lane.queued && error_word == before, "取り消して待てば、動いているものの終わりまで待つ");
    __CPROVER_assert(!finals && !released, "待っても放さない");
    CloseThreadpoolWork(work);
    __CPROVER_assert(finals == 1u && released == 1u && !common_lane.users && error_word == before && !locked && !raises, "静かなら、閉じたときに放す");
}

/* 範囲: 二回頼んだ仕事を閉じ、残りが動いてから放す (CBMC)。関数が動いているかの全ての場合。 */
/* cbmc::proof unwind(4) */
void threadpool_work_close(void) {
    DWORD before = begin();
    Object *work = asked_work(2u, before);
    BOOL running = nondet_bool() ? TRUE : FALSE;
    work->running = running ? 1u : 0u;
    CloseThreadpoolWork(work);
    __CPROVER_assert(!finals && error_word == before && !locked, "始まっていない分が残る間は放さない");
    run_next();
    __CPROVER_assert(!finals && work->pending == 1u && common_lane.queued == 1u, "残りは列の終わりへ並び直す");
    run_next();
    __CPROVER_assert(finals == !running, "動いているものが残る間は放さない");
    if (running) {
        locked = 1;
        others_finish();
        locked = 0;
    }
    __CPROVER_assert(finals == 1u && released == 1u && !common_lane.queued && !common_lane.users, "残りが全て終わってから放す");
}

/* 範囲: TrySubmitThreadpoolCallback を頼んで一度動かす (CBMC)。任意の版・フラグ・優先の環境、記憶とスレッドが取れない全ての場合。 */
/* cbmc::proof unwind(4) */
void threadpool_simple(void) {
    DWORD before = begin();
    ENVIRON environ = any_environ();
    BOOL made;
    scarce = TRUE;
    made = TrySubmitThreadpoolCallback(simple_function, 0, &environ);
    __CPROVER_assert(!locked, "錠を手放して戻る");
    if (!judged(&environ, made, before)) {
        return;
    }
    __CPROVER_assert(common_lane.queued == 1u && !finals, "一つの仕事が並ぶ");
    run_next();
    __CPROVER_assert(finals == 1u && !common_lane.users && released == allocated, "一度動けば放す");
}

/* 範囲: タイマー一つを作る・置く・動かす・閉じる (CBMC)。任意の間隔、過ぎた全ての時刻と 10001 単位の長さ。 */
/* cbmc::proof unwind(5) */
void threadpool_timer_life(void) {
    DWORD before = begin();
    LONGLONG due;
    DWORD period = nondet_dword();
    DWORD window = nondet_dword();
    BOOL cancel = nondet_bool() ? TRUE : FALSE;
    MILLIS wait;
    Object *timer = CreateThreadpoolTimer(work_function, 0, 0);
    wall = (LONGLONG)nondet_millis();
    __CPROVER_assume(wall > 0 && wall < (1ll << 62));
    /* 今からの長さと、過ぎた時刻。長さの割り算は threadpool_millis が確かめる。 */
    due = nondet_bool() ? -10001ll : (LONGLONG)(nondet_millis() >> 1);
    __CPROVER_assume(due <= wall);
    __CPROVER_assert(timer && !IsThreadpoolTimerSet(timer) && error_word == before, "作ったタイマーは置かれていない");
    wait = until(due);
    __CPROVER_assert(wait == (due < 0 ? 2u : 0), "過ぎた時刻と 0 はすぐで、長さは切り上げる");
    __CPROVER_assert(!SetThreadpoolTimerEx(timer, &due, period, window), "初めの期限の前には期限が無い");
    __CPROVER_assert(IsThreadpoolTimerSet(timer) && alarms == &timer->alarm && timer->alarm.due == clock_now + wait && error_word == before, "期限を待つ");
    if (nondet_bool()) {
        locked = 1;
        disarm(&timer->alarm);
        ring(timer, timer->alarm.due, timer->alarm.due);
        locked = 0;
        __CPROVER_assert(timer->pending == 1u && timer->alarm.armed == (period != 0), "期限に一回を頼み、間隔があれば次を待つ");
        __CPROVER_assert(IsThreadpoolTimerSet(timer), "動いた後も置かれている");
        busy = timer;
        __CPROVER_assert(SetThreadpoolTimerEx(timer, 0, 0, 0) == (period != 0) && !IsThreadpoolTimerSet(timer) && !alarms, "NULL は期限を外す");
        locked = 1;
        cancel_pending(timer);
        locked = 0;
    } else {
        WaitForThreadpoolTimerCallbacks(timer, cancel);
        __CPROVER_assert(IsThreadpoolTimerSet(timer) == !cancel && (alarms != 0) == !cancel, "取り消して待てば、期限も外す");
    }
    CloseThreadpoolTimer(timer);
    __CPROVER_assert(!alarms && released == 1u && !locked && error_word == before, "閉じれば期限を待たない");
    SetThreadpoolTimer(0, &due, period, window);
    IsThreadpoolTimerSet(0);
    WaitForThreadpoolTimerCallbacks(0, cancel);
    CloseThreadpoolTimer(0);
    CreateThreadpoolTimer(0, 0, 0);
    __CPROVER_assert(raises == 5u && error_word == ERROR_INVALID_PARAMETER, "NULL は例外");
}

/* 範囲: 待ち一つを作る・置く・済ませる・閉じる (CBMC)。任意の対象と断る状態、合図と時間切れ、取り消すかの全ての場合。 */
/* cbmc::proof unwind(5) */
void threadpool_wait_life(void) {
    DWORD before = begin();
    HANDLE object = (HANDLE)nondet_dword();
    LONGLONG due = 0;
    BOOL timed_out = nondet_bool() ? TRUE : FALSE;
    BOOL cancel = nondet_bool() ? TRUE : FALSE;
    Object *wait = CreateThreadpoolWait(wait_function, 0, 0);
    departing = &wait->watch;
    refusal = nondet_dword();
    __CPROVER_assert(wait && error_word == before, "作っても最後のエラーを変えない");
    __CPROVER_assert(!SetThreadpoolWaitEx(wait, object, nondet_bool() ? &due : 0, 0), "初めは置かれていない");
    __CPROVER_assert(!object || !refusal, "置けない対象は例外");
    __CPROVER_assert((wait->watch.watcher != 0) == (object != 0) && error_word == before, "対象があれば待つ");
    if (object && nondet_bool()) {
        locked = 1;
        answer_object(wait, timed_out, clock_now);
        __CPROVER_assert(wait->watch.leaving && wait->pending == 1u, "一度だけ待つ");
        wait->watch.watcher = 0;
        locked = 0;
        __CPROVER_assert(!SetThreadpoolWaitEx(wait, 0, 0, 0) && wait->pending == 1u, "済んだ待ちは外せず、頼んだ一回は残る");
        if (cancel) {
            WaitForThreadpoolWaitCallbacks(wait, TRUE);
            __CPROVER_assert(!wait->pending && !wait->answers, "取り消せば答えも捨てる");
        } else {
            run_next();
            __CPROVER_assert(told == (timed_out ? 0x102u : 0) && !wait->answers, "済んだ理由を渡す");
        }
    } else {
        SetThreadpoolWait(wait, 0, 0);
        __CPROVER_assert(!wait->watch.watcher && !wait->set, "NULL は待つのをやめる");
    }
    CloseThreadpoolWait(wait);
    __CPROVER_assert(!common_lane.users && !locked && error_word == before && !raises, "閉じれば放す");
    WaitForThreadpoolWaitCallbacks(0, cancel);
    CreateThreadpoolWait(0, 0, 0);
    __CPROVER_assert(raises == 2u && error_word == ERROR_INVALID_PARAMETER, "NULL は例外");
}

/* 範囲: 自分の置き場を作る・上限と下限を変える・閉じる (CBMC)。0 でない任意の上限と 2 までの下限、スレッドが取れない全ての場合、仕事があるかどうか。 */
/* cbmc::proof unwind(4) */
void threadpool_pool_life(void) {
    DWORD before = begin();
    DWORD most = nondet_dword();
    DWORD least = nondet_dword();
    ENVIRON environ = {.version = 1u};
    BOOL used = nondet_bool() ? TRUE : FALSE;
    Lane *pool;
    Object *work;
    __CPROVER_assume(least <= 2u && most != 0);
    __CPROVER_assert(!CreateThreadpool((LPVOID)1u) && raises == 1u, "NULL でない引数は例外");
    raises = 0;
    error_word = before;
    pool = CreateThreadpool(0);
    __CPROVER_assert(pool && common_lane.beside == pool && error_word == before, "見張る道に加わる");
    SetThreadpoolThreadMaximum(pool, most);
    scarce = TRUE;
    if (SetThreadpoolThreadMinimum(pool, least)) {
        __CPROVER_assert(pool->threads >= least && error_word == before, "下限までスレッドを足す");
    } else {
        __CPROVER_assert(error_word == ERROR_NOT_ENOUGH_MEMORY, "足せなければ ERROR_NOT_ENOUGH_MEMORY");
        error_word = before;
    }
    __CPROVER_assert(limit(pool) >= least && limit(pool) >= pool->threads && !locked, "下限は上限を押し上げる");
    scarce = FALSE;
    environ.pool = pool;
    work = used ? CreateThreadpoolWork(work_function, 0, &environ) : 0;
    CloseThreadpool(pool);
    __CPROVER_assert(error_word == before && !locked, "閉じても最後のエラーを変えない");
    if (used) {
        SubmitThreadpoolWork(work);
        __CPROVER_assert(pool->queued == 1u && !short_handed(pool), "閉じた後の仕事は並ぶだけ");
        WaitForThreadpoolWorkCallbacks(work, TRUE);
        CloseThreadpoolWork(work);
    }
    locked = 1;
    if (pool->threads) {
        __CPROVER_assert(common_lane.beside == pool, "スレッドが残る間は放さない");
        pool->threads = 0;
        settle_lane(pool);
    }
    __CPROVER_assert(!common_lane.beside && released == allocated, "物とスレッドが去れば放す");
    locked = 0;
    CloseThreadpool(0);
    SetThreadpoolThreadMaximum(0, most);
    SetThreadpoolThreadMinimum(0, least);
    __CPROVER_assert(raises == 3u, "NULL は例外");
}

/* 範囲: 仕事二つの組を片付ける (CBMC)。任意の cleanup、取り消すかの全ての場合。 */
/* cbmc::proof unwind(3) */
void threadpool_group_life(void) {
    DWORD before = begin();
    ENVIRON environ = {.version = 1u, .cancel = cancel_function, .finalize = finalizes};
    BOOL cancel = nondet_bool() ? TRUE : FALSE;
    LPVOID cleanup = (LPVOID)nondet_dword();
    Group *group = CreateThreadpoolCleanupGroup();
    Object *first;
    Object *second;
    __CPROVER_assert(group && error_word == before, "組を作る");
    environ.group = group;
    first = CreateThreadpoolWork(work_function, 0, &environ);
    second = CreateThreadpoolWork(work_function, 0, &environ);
    __CPROVER_assert(group->members == first && first->sibling == second && !second->sibling, "作った順に並ぶ");
    CloseThreadpoolCleanupGroupMembers(group, cancel, cleanup);
    __CPROVER_assert(!group->members && !common_lane.users && !locked, "全ての一員を放す");
    __CPROVER_assert(finals == 2u && cancels == 2u && cancelled_with == cleanup, "どの物にも、取り消しの関数と終わりの関数を一度ずつ呼ぶ");
    CloseThreadpoolCleanupGroup(group);
    __CPROVER_assert(released == allocated && error_word == before && !raises, "組を放す");
    CloseThreadpoolCleanupGroup(0);
    CloseThreadpoolCleanupGroupMembers(0, cancel, cleanup);
    __CPROVER_assert(raises == 2u, "NULL は例外");
}

/* 範囲: 動いていて残りもある仕事の組を取り消して片付ける (CBMC)。先に閉じたかの全ての場合。 */
/* cbmc::proof unwind(3) */
void threadpool_group_busy(void) {
    DWORD before = begin();
    ENVIRON environ = {.version = 1u, .cancel = cancel_function, .finalize = finalizes};
    BOOL closed = nondet_bool() ? TRUE : FALSE;
    Group *group = CreateThreadpoolCleanupGroup();
    Object *work;
    environ.group = group;
    work = CreateThreadpoolWork(work_function, 0, &environ);
    busy = work;
    SubmitThreadpoolWork(work);
    work->running = 1u;
    if (closed) {
        CloseThreadpoolWork(work);
        __CPROVER_assert(group->members == work && !finals, "動いている間は組に残る");
    }
    CloseThreadpoolCleanupGroupMembers(group, TRUE, 0);
    __CPROVER_assert(!group->members && !common_lane.queued && !common_lane.users && !locked && error_word == before, "始まっていない分を取り消し、動いているものの終わりを待って放す");
    __CPROVER_assert(finals == 1u && cancels == !closed, "閉じた物には取り消しの関数を呼ばない");
}

/* 範囲: 動いている関数の中から使う関数 (CBMC)。任意のスレッドの数と上限、一度目・二度目・NULL。 */
/* cbmc::proof unwind(3) */
void threadpool_instance(void) {
    DWORD before = begin();
    static CRITICAL_SECTION section = {1u};
    BOOL lengthy = nondet_bool() ? TRUE : FALSE;
    Object *work = CreateThreadpoolWork(work_function, 0, 0);
    Instance instance = {.object = work, .lane = &common_lane, .lengthy = lengthy};
    Instance bare = {.object = work, .lane = &common_lane};
    BOOL spare;
    BOOL answer;
    common_lane.idle = nondet_dword();
    common_lane.threads = nondet_dword();
    common_lane.most = nondet_dword();
    spare = common_lane.idle || common_lane.threads < common_lane.most;
    answer = CallbackMayRunLong(&instance);
    if (lengthy) {
        __CPROVER_assert(!answer && raises == 1u, "もう長い関数は例外");
    } else {
        __CPROVER_assert(answer == spare && !raises && error_word == (spare ? before : ERROR_TOO_MANY_THREADS), "他のスレッドがあるか");
        CallbackMayRunLong(&instance);
        __CPROVER_assert(raises == 1u, "二度目は例外");
    }
    error_word = before;
    SetEventWhenCallbackReturns(&instance, (HANDLE)20u);
    ReleaseSemaphoreWhenCallbackReturns(&instance, (HANDLE)24u, 3u);
    ReleaseMutexWhenCallbackReturns(&instance, (HANDLE)28u);
    LeaveCriticalSectionWhenCallbackReturns(&instance, &section);
    FreeLibraryWhenCallbackReturns(&instance, (HANDLE)32u);
    __CPROVER_assert(raises == 1u && error_word == before && instance.count == 3u, "一度目は覚える");
    SetEventWhenCallbackReturns(&instance, (HANDLE)36u);
    ReleaseSemaphoreWhenCallbackReturns(&instance, (HANDLE)36u, 4u);
    ReleaseMutexWhenCallbackReturns(&instance, (HANDLE)36u);
    LeaveCriticalSectionWhenCallbackReturns(&instance, &section);
    FreeLibraryWhenCallbackReturns(&instance, (HANDLE)36u);
    __CPROVER_assert(raises == 6u && instance.event == (HANDLE)20u && instance.count == 3u, "二度目は例外で、前のものを残す");
    returned(&instance);
    __CPROVER_assert(steps == 4u && !section.held && signalled == (HANDLE)20u, "全てを決まった順にする");
    returned(&bare);
    __CPROVER_assert(steps == 4u, "覚えていなければ何もしない");
    work->running = 1u;
    error_word = before;
    DisassociateCurrentThreadFromCallback(&bare);
    __CPROVER_assert(!work->running && bare.apart && error_word == before && raises == 6u, "動いている数から外す");
    DisassociateCurrentThreadFromCallback(&bare);
    __CPROVER_assert(!work->running && raises == 7u, "二度目は例外");
    CallbackMayRunLong(0);
    DisassociateCurrentThreadFromCallback(0);
    SetEventWhenCallbackReturns(0, 0);
    ReleaseSemaphoreWhenCallbackReturns(0, 0, 0);
    ReleaseMutexWhenCallbackReturns(0, 0);
    LeaveCriticalSectionWhenCallbackReturns(0, 0);
    FreeLibraryWhenCallbackReturns(0, 0);
    __CPROVER_assert(raises == 14u && !locked, "NULL は例外");
}

static DWORD io_calls;
static DWORD io_result;
static DWORD io_bytes;
static LPVOID io_overlapped;

static void WINAPI io_function(Instance *instance, LPVOID context, LPVOID overlapped, DWORD result, DWORD bytes, Object *io) {
    (void)instance;
    (void)context;
    (void)io;
    __CPROVER_assert(!locked, "関数は錠の外で呼ぶ");
    io_calls++;
    io_result = result;
    io_bytes = bytes;
    io_overlapped = overlapped;
}

HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads) {
    __CPROVER_assert(!threads && (port ? file != INVALID_HANDLE_VALUE && key != 0 : file == INVALID_HANDLE_VALUE && !key), "ポートを一つ作り、ファイルは物を鍵にして結ぶ");
    if (port && nondet_bool()) {
        error_word = ERROR_INVALID_PARAMETER;
        return 0;
    }
    return (HANDLE)40u;
}

BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *bytes, DWORD *key, IOSTATUS **overlapped, DWORD milliseconds) {
    (void)port;
    (void)bytes;
    (void)key;
    (void)overlapped;
    (void)milliseconds;
    __CPROVER_assert(0, "知らせを読むスレッドの本体はここでは動かさない");
    return FALSE;
}

/* 範囲: CreateThreadpoolIo の物の一回の読み書き (CBMC)。結べる・結べない、取り消して待つ・済んで関数が動く、任意の結果と転送量。 */
/* cbmc::proof unwind(4) */
void threadpool_io_life(void) {
    DWORD before = begin();
    ENVIRON environ = {.version = 1u, .finalize = finalizes};
    static IOSTATUS status;
    DWORD result = nondet_dword();
    DWORD bytes = nondet_dword();
    BOOL dropped = nondet_bool() ? TRUE : FALSE;
    Object *io = CreateThreadpoolIo((HANDLE)20u, io_function, 0, &environ);
    __CPROVER_assert(!locked, "錠を手放して戻る");
    if (!io) {
        __CPROVER_assert(error_word == ERROR_INVALID_PARAMETER && !finals && !common_lane.users, "結べなければ、終わりの関数を呼ばずに放す");
        return;
    }
    __CPROVER_assert(error_word == before && !raises, "成功なら最後のエラーを変えない");
    StartThreadpoolIo(io);
    __CPROVER_assert(io->expected == 1u && !is_quiet(io), "済むまで静かでない");
    if (dropped) {
        WaitForThreadpoolIoCallbacks(io, TRUE);
        __CPROVER_assert(!io->expected && io->discard == 1u, "取り消して待てば、済むのを待たない");
    }
    lock_pool();
    deliver(io, &status, result, bytes);
    unlock_pool();
    if (dropped) {
        __CPROVER_assert(!io->discard && !common_lane.queued, "取り消した読み書きでは関数を呼ばない");
    } else {
        run_next();
        __CPROVER_assert(io_calls == 1u && io_result == result && io_bytes == bytes && io_overlapped == &status, "済んだ値を関数へ渡す");
    }
    __CPROVER_assert(is_quiet(io), "静かになる");
    CloseThreadpoolIo(io);
    __CPROVER_assert(finals == 1u && !common_lane.users && !locked, "閉じれば放す");
}

/* 範囲: 取り消して待った後の次の読み書きと、済む前の片付け (CBMC)。二つの完了のうち先の一つだけが関数を呼び、物は最後の完了が届くまで残る。 */
/* cbmc::proof unwind(4) */
void threadpool_io_restart(void) {
    ENVIRON environ = {.version = 1u, .finalize = finalizes};
    static IOSTATUS first;
    static IOSTATUS second;
    Object *io;
    Group *group;
    BOOL grouped = nondet_bool() ? TRUE : FALSE;
    begin();
    group = CreateThreadpoolCleanupGroup();
    environ.group = group;
    io = CreateThreadpoolIo((HANDLE)20u, io_function, 0, &environ);
    if (!io) {
        return;
    }
    StartThreadpoolIo(io);
    WaitForThreadpoolIoCallbacks(io, TRUE);
    StartThreadpoolIo(io);
    lock_pool();
    deliver(io, &first, 0u, 1u);
    unlock_pool();
    run_next();
    __CPROVER_assert(io_calls == 1u && io_overlapped == &first && is_quiet(io) && io->discard == 1u, "先に届いた完了が関数を呼ぶ");
    if (grouped) {
        CloseThreadpoolCleanupGroupMembers(group, TRUE, 0);
    } else {
        CloseThreadpoolIo(io);
    }
    __CPROVER_assert(common_lane.users == 1u && !locked, "残りの完了が届くまで放さない");
    lock_pool();
    deliver(io, &second, 0u, 1u);
    unlock_pool();
    __CPROVER_assert(io_calls == 1u && !common_lane.queued && !common_lane.users && finals == 1u && !locked, "最後の完了は関数を呼ばず、物を放す");
}
