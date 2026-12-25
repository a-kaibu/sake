/*
 * スレッドの置き場 (kernelbase.dll の一部): 裏のスレッドに仕事を頼む kernel32 の QueueUserWorkItem、タイマーの列
 * (CreateTimerQueue など)、待ちの登録 (RegisterWaitForSingleObject など)。Windows では ntdll がユーザーモードで持つ仕組みで、
 * スレッドと待ちは kernel32 の関数 (CreateThread・WaitForMultipleObjects) で作る。測った決まりは docs/measured/kernel32.md の
 * スレッドの置き場の章、確かめた行は docs/crt.toml。
 *
 * - 道 (Lane): 仕事の列と、それを動かすスレッド。普通の道、タイマーのスレッドの道 (WT_EXECUTEINTIMERTHREAD)、待つスレッドの道
 *   (WT_EXECUTEINWAITTHREAD) の三つ。後の二つはスレッドが一つなので、関数が重ならない。
 * - 見張り (watches): 期限の来たタイマーの仕事を道に置き、どのスレッドもふさがって進まない道にスレッドを足す。
 * - 待つスレッド (waits): 登録した対象を 63 個まで一度に待ち、合図か時間切れの仕事を道に置く。
 *
 * どの状態も錠 pool の中で読み書きし、頼まれた関数は錠の外で呼ぶ。
 */
#include "pool.h"

/* 普通の道のスレッドが、進まない間も待たずに増える数、進まないと見なす時間、全ての数の上限 (Windows の既定の上限は 500)。 */
#define READY_THREADS 4u
#define STALLED_MILLIS 10u
#define MOST_THREADS 500u

/* 一つの待つスレッドが受け持つ登録の数 (WaitForMultipleObjects の 64 個から、起こすイベントを除く)。 */
#define WAITER_ENTRIES 63u

/* 登録か列の消し終わりを待つスレッドの覚え。 */
typedef struct {
    BOOL done;
} Gone;

typedef struct Entry Entry;
typedef struct Queue Queue;
typedef struct Waiter Waiter;

/* 頼まれた一回の仕事。 */
typedef struct Job {
    struct Job *next;
    THREAD_START work;
    LPVOID parameter;
    /* 登録の仕事なら、その登録と、時間切れで動くか。QueueUserWorkItem の仕事なら NULL。 */
    Entry *owner;
    BOOL timed_out;
} Job;

typedef struct {
    Job *first;
    Job *last;
    DWORD queued;
    /* 仕事を待っているスレッドと、全てのスレッドの数。 */
    DWORD idle;
    DWORD threads;
    /* すぐに増やす数と、上限。 */
    DWORD ready;
    DWORD most;
    /* 最後に仕事を取るかスレッドを足した時刻。 */
    MILLIS moved;
    volatile DWORD wake;
} Lane;

/* 消すときの約束: 動いている仕事が全て終わったら、イベントを合図するか、待つスレッドに知らせる。 */
typedef struct {
    HANDLE event;
    Gone *gone;
} Promise;

/* タイマーか待ちの登録。 */
struct Entry {
    WAIT_OR_TIMER function;
    LPVOID parameter;
    Lane *lane;
    /* 待ちの登録が一度だけ動くか。 */
    BOOL once;
    /* 期限か合図を待っているか。 */
    BOOL armed;
    /* 動かない登録になったか (一度きりのタイマーが動いた)。 */
    BOOL spent;
    BOOL deleted;
    /* 道に置いたか動いている仕事の数。 */
    DWORD outstanding;
    Promise promise;
    /* 登録と一緒に取った一回分の仕事と、使っているか。 */
    Job own;
    BOOL own_used;
    MILLIS due;
    /* タイマー: 間隔、期限の順の次、列とその中の次。 */
    DWORD period;
    Entry *later;
    Queue *queue;
    Entry *sibling;
    /* 待ち: 対象、時間切れ、受け持つスレッド。 */
    HANDLE object;
    DWORD milliseconds;
    Waiter *waiter;
};

struct Queue {
    Entry *entries;
    BOOL deleted;
    Promise promise;
};

struct Waiter {
    Waiter *next;
    HANDLE wake;
    Entry *entries[WAITER_ENTRIES];
    DWORD count;
    /* 待つ前に一つ増える数。変わったら、前に待っていた対象をもう待っていない。 */
    DWORD turn;
};

static volatile DWORD pool;
static Lane common = {0, 0, 0, 0, 0, READY_THREADS, MOST_THREADS, 0, 0};
static Lane timer_lane = {0, 0, 0, 0, 0, 1u, 1u, 0, 0};
static Lane wait_lane = {0, 0, 0, 0, 0, 1u, 1u, 0, 0};
/* 期限を待つタイマー (期限の順)。 */
static Entry *timers;
static Queue default_queue;
static BOOL watching;
static volatile DWORD watch_wake;
static Waiter *waiters;
static volatile DWORD waiters_turned;
static volatile DWORD entries_gone;
/* timeGetTime を 64 ビットに伸ばした時刻。 */
static MILLIS clock_now;

static void lock_pool(void) {
    AcquireSRWLockExclusive(&pool);
}

static void unlock_pool(void) {
    ReleaseSRWLockExclusive(&pool);
}

static void sleep_in_pool(volatile DWORD *variable, DWORD milliseconds) {
    SleepConditionVariableSRW(variable, &pool, milliseconds, 0);
}

static LPVOID take_memory(DWORD size) {
    return HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, size);
}

static void give_memory(LPVOID block) {
    HeapFree(GetProcessHeap(), 0, block);
}

/* 前に見た時刻 `before` の後で時計が `ticks` を指すときの、64 ビットの時刻。 */
static MILLIS extended(MILLIS before, DWORD ticks) {
    return before + (DWORD)(ticks - (DWORD)before);
}

static MILLIS now(void) {
    clock_now = extended(clock_now, timeGetTime());
    return clock_now;
}

/* 時刻 `at` から期限 `due` までの、一度に眠る長さ (過ぎていれば 0)。 */
static DWORD span(MILLIS at, MILLIS due) {
    if (due <= at) {
        return 0;
    }
    return due - at < INFINITE ? (DWORD)(due - at) : INFINITE - 1u;
}

/* 期限 `due` に動いたタイマーの次の期限。遅れて次も過ぎていれば、今から間隔の後。 */
static MILLIS next_due(MILLIS due, DWORD period, MILLIS at) {
    return due + period > at ? due + period : at + period;
}

/* 閉じてよいスレッドを一つ始める。始められたか。 */
static BOOL start_thread(THREAD_START start, LPVOID parameter) {
    HANDLE thread = CreateThread(0, 0, start, parameter, 0, 0);
    return thread ? CloseHandle(thread) : FALSE;
}

/* ---- 道 ---- */

static void append(Lane *lane, Job *job) {
    job->next = 0;
    if (lane->first) {
        lane->last->next = job;
    } else {
        lane->first = job;
    }
    lane->last = job;
    lane->queued++;
}

static Job *take_job(Lane *lane) {
    Job *job = lane->first;
    if (job) {
        lane->first = job->next;
        lane->queued--;
    }
    return job;
}

static void drop_job(Job *job) {
    if (job->owner && job == &job->owner->own) {
        job->owner->own_used = FALSE;
    } else {
        give_memory(job);
    }
}

/* 登録 `owner` の、まだ始まっていない仕事を列から外す。 */
static void cancel_jobs(Lane *lane, Entry *owner) {
    Job *job = lane->first;
    lane->first = 0;
    lane->queued = 0;
    while (job) {
        Job *next = job->next;
        if (job->owner == owner) {
            owner->outstanding--;
            drop_job(job);
        } else {
            append(lane, job);
        }
        job = next;
    }
}

static void settle(Entry *entry);
static DWORD WINAPI watches(LPVOID parameter);

/* 仕事を取るスレッドが足りず、まだ増やせるか。 */
static BOOL short_handed(const Lane *lane) {
    return lane->queued > lane->idle && lane->threads < lane->most;
}

/* スレッドが足りなければ、進まない間に足すように見張りを起こす。 */
static void call_watch(const Lane *lane) {
    if (short_handed(lane)) {
        WakeConditionVariable(&watch_wake);
    }
}

static DWORD WINAPI works(LPVOID parameter) {
    Lane *lane = (Lane *)parameter;
    lock_pool();
    for (;;) {
        Job *job = take_job(lane);
        Entry *owner;
        if (!job) {
            lane->idle++;
            sleep_in_pool(&lane->wake, INFINITE);
            lane->idle--;
            continue;
        }
        lane->moved = now();
        call_watch(lane);
        owner = job->owner;
        {
            Job copy = *job;
            drop_job(job);
            unlock_pool();
            if (owner) {
                owner->function(copy.parameter, copy.timed_out);
            } else {
                copy.work(copy.parameter);
            }
        }
        lock_pool();
        if (owner) {
            owner->outstanding--;
            settle(owner);
        }
    }
}

/* 道にスレッドを一つ足す。足せたか。 */
static BOOL grow(Lane *lane) {
    lane->moved = now();
    if (!start_thread(works, lane)) {
        return FALSE;
    }
    lane->threads++;
    return TRUE;
}

/* 仕事を道に置いた後で、動かすスレッドを用意する。`eager` なら進まないかを見ずに足す。 */
static void man(Lane *lane, BOOL eager) {
    if (short_handed(lane) && (eager || lane->threads < lane->ready)) {
        grow(lane);
    } else {
        WakeConditionVariable(&lane->wake);
        call_watch(lane);
    }
}

/* 道に少なくとも一つのスレッドと、見張りのスレッドがあるか (無ければ始める)。 */
static BOOL staffed(Lane *lane) {
    if (!watching) {
        watching = start_thread(watches, 0);
    }
    return watching && (lane->threads || grow(lane));
}

/* ---- 登録 ---- */

static void unlink_entry(Queue *queue, Entry *entry) {
    Entry **at = &queue->entries;
    while (*at != entry) {
        at = &(*at)->sibling;
    }
    *at = entry->sibling;
}

/* 約束を果たす。 */
static void keep_promise(const Promise *promise) {
    if (promise->event) {
        SetEvent(promise->event);
    }
    if (promise->gone) {
        promise->gone->done = TRUE;
        WakeAllConditionVariable(&entries_gone);
    }
}

static void settle_queue(Queue *queue) {
    if (queue->deleted && !queue->entries) {
        keep_promise(&queue->promise);
        give_memory(queue);
    }
}

/* 消した登録の仕事が全て終わっていれば、約束を果たして放す。 */
static void settle(Entry *entry) {
    Queue *queue = entry->queue;
    if (!entry->deleted || entry->outstanding) {
        return;
    }
    if (queue) {
        unlink_entry(queue, entry);
    }
    keep_promise(&entry->promise);
    give_memory(entry);
    if (queue) {
        settle_queue(queue);
    }
}

/* 登録の関数を一回動かす仕事を道に置く。仕事を置く記憶が無ければ、前の仕事が残っているのでそれに任せる。 */
static void fire(Entry *entry, BOOL timed_out) {
    Job *job = entry->own_used ? (Job *)take_memory(sizeof(Job)) : &entry->own;
    if (!job) {
        return;
    }
    if (job == &entry->own) {
        entry->own_used = TRUE;
    }
    job->owner = entry;
    job->parameter = entry->parameter;
    job->timed_out = timed_out;
    entry->outstanding++;
    append(entry->lane, job);
    man(entry->lane, FALSE);
}

/* 消した印を付け、始まっていない仕事を外す。動いている仕事が無ければすぐに放す。放したか。 */
static BOOL retire(Entry *entry, Promise promise) {
    BOOL idle;
    cancel_jobs(entry->lane, entry);
    entry->deleted = TRUE;
    entry->promise = promise;
    idle = entry->outstanding == 0;
    settle(entry);
    return idle;
}

/*
 * 消す関数の `completion` の意味: NULL は待たない、INVALID_HANDLE_VALUE は動いている関数の終わりまで待つ、他は終わりに
 * 合図するイベント。
 */
static Promise promised(HANDLE completion, Gone *gone) {
    Promise promise = {0, 0};
    if (completion == INVALID_HANDLE_VALUE) {
        promise.gone = gone;
    } else {
        promise.event = completion;
    }
    return promise;
}

/* 消し終わったか、待つ約束なら待った後の答え。動いている関数を残せば ERROR_IO_PENDING。 */
static DWORD finished(BOOL idle, const Promise *promise) {
    if (promise->gone) {
        while (!promise->gone->done) {
            sleep_in_pool(&entries_gone, INFINITE);
        }
        return ERROR_SUCCESS;
    }
    return idle ? ERROR_SUCCESS : ERROR_IO_PENDING;
}

/* API の答え: 成功なら呼ぶ前の最後のエラーに戻して TRUE、他は `error` で FALSE。 */
static BOOL answered(DWORD before, DWORD error) {
    SetLastError(error == ERROR_SUCCESS ? before : error);
    return error == ERROR_SUCCESS;
}

/* 登録のフラグの道。 */
static Lane *lane_of(DWORD flags) {
    if (flags & WT_EXECUTEINTIMERTHREAD) {
        return &timer_lane;
    }
    return flags & WT_EXECUTEINWAITTHREAD ? &wait_lane : &common;
}

/* ---- タイマー ---- */

static void disarm(Entry *entry) {
    Entry **at = &timers;
    if (!entry->armed) {
        return;
    }
    while (*at != entry) {
        at = &(*at)->later;
    }
    *at = entry->later;
    entry->armed = FALSE;
}

/* 期限 `due` で待たせる。同じ期限なら、先に待ったものの後。 */
static void arm(Entry *entry, MILLIS due) {
    Entry **at = &timers;
    entry->due = due;
    while (*at && (*at)->due <= due) {
        at = &(*at)->later;
    }
    entry->later = *at;
    *at = entry;
    entry->armed = TRUE;
}

/* 今から `due` の後と `period` ごとに動くようにする。INFINITE は期限を持たない。 */
static void schedule(Entry *entry, DWORD due, DWORD period) {
    disarm(entry);
    entry->period = period;
    if (due != INFINITE) {
        arm(entry, now() + due);
        WakeConditionVariable(&watch_wake);
    }
}

static void expire(Entry *entry, MILLIS at) {
    MILLIS due = entry->due;
    disarm(entry);
    /* 間隔があれば、WT_EXECUTEONLYONCE でも繰り返す (guest/pool.golden の timer.only_once.count)。 */
    if (entry->period) {
        arm(entry, next_due(due, entry->period, at));
    } else {
        entry->spent = TRUE;
    }
    fire(entry, TRUE);
}

static DWORD WINAPI watches(LPVOID parameter) {
    (void)parameter;
    lock_pool();
    for (;;) {
        MILLIS at = now();
        DWORD wait = INFINITE;
        while (timers && timers->due <= at) {
            expire(timers, at);
        }
        if (timers) {
            wait = span(at, timers->due);
        }
        if (short_handed(&common)) {
            DWORD stalled = span(at, common.moved + STALLED_MILLIS);
            if (stalled == 0) {
                grow(&common);
                continue;
            }
            wait = stalled < wait ? stalled : wait;
        }
        sleep_in_pool(&watch_wake, wait);
    }
}

BOOL WINAPI QueueUserWorkItem(THREAD_START work, LPVOID parameter, DWORD flags) {
    DWORD before = GetLastError();
    DWORD error = ERROR_NOT_ENOUGH_MEMORY;
    Job *job = (Job *)take_memory(sizeof(Job));
    if (!job) {
        return answered(before, error);
    }
    job->work = work;
    job->parameter = parameter;
    lock_pool();
    if (staffed(&common)) {
        append(&common, job);
        man(&common, flags & WT_EXECUTELONGFUNCTION ? TRUE : FALSE);
        error = ERROR_SUCCESS;
    }
    unlock_pool();
    if (error != ERROR_SUCCESS) {
        give_memory(job);
    }
    return answered(before, error);
}

HANDLE WINAPI CreateTimerQueue(void) {
    DWORD before = GetLastError();
    Queue *queue = (Queue *)take_memory(sizeof(Queue));
    answered(before, queue ? ERROR_SUCCESS : ERROR_NOT_ENOUGH_MEMORY);
    return (HANDLE)queue;
}

static Entry *new_entry(WAIT_OR_TIMER function, LPVOID parameter, DWORD flags) {
    Entry *entry = (Entry *)take_memory(sizeof(Entry));
    if (entry) {
        entry->function = function;
        entry->parameter = parameter;
        entry->lane = lane_of(flags);
        entry->once = flags & WT_EXECUTEONLYONCE ? TRUE : FALSE;
    }
    return entry;
}

BOOL WINAPI CreateTimerQueueTimer(HANDLE *timer, HANDLE queue, WAIT_OR_TIMER function, LPVOID parameter, DWORD due, DWORD period, DWORD flags) {
    DWORD before = GetLastError();
    DWORD error = ERROR_NOT_ENOUGH_MEMORY;
    Entry *entry;
    *timer = 0;
    entry = new_entry(function, parameter, flags);
    if (!entry) {
        return answered(before, error);
    }
    lock_pool();
    if (staffed(entry->lane)) {
        entry->queue = queue ? (Queue *)queue : &default_queue;
        entry->sibling = entry->queue->entries;
        entry->queue->entries = entry;
        /* 関数が先に動いても見えるように、動かす前に書く。 */
        *timer = (HANDLE)entry;
        schedule(entry, due, period);
        error = ERROR_SUCCESS;
    }
    unlock_pool();
    if (error != ERROR_SUCCESS) {
        give_memory(entry);
    }
    return answered(before, error);
}

BOOL WINAPI ChangeTimerQueueTimer(HANDLE queue, HANDLE timer, DWORD due, DWORD period) {
    DWORD before = GetLastError();
    Entry *entry = (Entry *)timer;
    (void)queue;
    if (!entry) {
        return answered(before, ERROR_INVALID_PARAMETER);
    }
    lock_pool();
    if (!entry->spent) {
        schedule(entry, due, period);
    }
    unlock_pool();
    return answered(before, ERROR_SUCCESS);
}

BOOL WINAPI DeleteTimerQueueTimer(HANDLE queue, HANDLE timer, HANDLE completion) {
    DWORD before = GetLastError();
    Entry *entry = (Entry *)timer;
    Gone gone = {FALSE};
    Promise promise = promised(completion, &gone);
    DWORD error;
    (void)queue;
    if (!entry) {
        return answered(before, ERROR_INVALID_PARAMETER);
    }
    lock_pool();
    disarm(entry);
    error = finished(retire(entry, promise), &promise);
    unlock_pool();
    return answered(before, error);
}

BOOL WINAPI DeleteTimerQueueEx(HANDLE handle, HANDLE completion) {
    DWORD before = GetLastError();
    Queue *queue = (Queue *)handle;
    Gone gone = {FALSE};
    Promise promise = promised(completion, &gone);
    Promise nothing = {0, 0};
    Entry *entry;
    BOOL idle;
    DWORD error;
    if (!queue) {
        return answered(before, ERROR_INVALID_HANDLE);
    }
    lock_pool();
    entry = queue->entries;
    while (entry) {
        Entry *next = entry->sibling;
        if (!entry->deleted) {
            disarm(entry);
            retire(entry, nothing);
        }
        entry = next;
    }
    queue->deleted = TRUE;
    queue->promise = promise;
    idle = queue->entries == 0;
    settle_queue(queue);
    error = finished(idle, &promise);
    unlock_pool();
    return answered(before, error);
}

BOOL WINAPI DeleteTimerQueue(HANDLE queue) {
    return DeleteTimerQueueEx(queue, 0);
}

/* ---- 待ちの登録 ---- */

/* 時刻 `at` から待たせる。 */
static void await(Entry *entry, MILLIS at) {
    entry->armed = TRUE;
    entry->due = entry->milliseconds == INFINITE ? ~(MILLIS)0 : at + entry->milliseconds;
}

/* 合図か時間切れの仕事を置き、一度きりでなければ待たせ直す。 */
static void answer_wait(Entry *entry, BOOL timed_out, MILLIS at) {
    entry->armed = FALSE;
    if (!entry->once) {
        await(entry, at);
    }
    fire(entry, timed_out);
}

/* 外す登録を詰める。 */
static void compact(Waiter *waiter) {
    DWORD kept = 0;
    DWORD i;
    for (i = 0; i < waiter->count; i++) {
        if (!waiter->entries[i]->spent) {
            waiter->entries[kept++] = waiter->entries[i];
        }
    }
    waiter->count = kept;
}

static DWORD WINAPI waits(LPVOID parameter) {
    Waiter *waiter = (Waiter *)parameter;
    Entry *asked[WAITER_ENTRIES];
    HANDLE objects[WAITER_ENTRIES + 1u];
    objects[0] = waiter->wake;
    lock_pool();
    for (;;) {
        MILLIS at = now();
        MILLIS first = ~(MILLIS)0;
        DWORD count = 0;
        DWORD answer;
        DWORD i;
        compact(waiter);
        for (i = 0; i < waiter->count; i++) {
            Entry *entry = waiter->entries[i];
            if (entry->armed) {
                asked[count] = entry;
                objects[++count] = entry->object;
                first = entry->due < first ? entry->due : first;
            }
        }
        waiter->turn++;
        WakeAllConditionVariable(&waiters_turned);
        unlock_pool();
        answer = WaitForMultipleObjects(count + 1u, objects, FALSE, first == ~(MILLIS)0 ? INFINITE : span(at, first));
        if (answer == WAIT_FAILED) {
            CrtUnsupported("RegisterWaitForSingleObject", "待てない対象か、登録の間に閉じた対象");
        }
        lock_pool();
        at = now();
        answer &= ~WAIT_ABANDONED_0;
        if (answer - 1u < count) {
            answer_wait(asked[answer - 1u], FALSE, at);
        }
        for (i = 0; i < count; i++) {
            if (asked[i]->armed && asked[i]->due <= at) {
                answer_wait(asked[i], TRUE, at);
            }
        }
    }
}

/* 空きのある待つスレッド。無ければ始める。始められなければ NULL。 */
static Waiter *roomy_waiter(void) {
    Waiter *waiter;
    for (waiter = waiters; waiter; waiter = waiter->next) {
        if (waiter->count < WAITER_ENTRIES) {
            return waiter;
        }
    }
    waiter = (Waiter *)take_memory(sizeof(Waiter));
    if (!waiter) {
        return 0;
    }
    waiter->wake = CreateEventA(0, FALSE, FALSE, 0);
    if (waiter->wake && start_thread(waits, waiter)) {
        waiter->next = waiters;
        waiters = waiter;
        return waiter;
    }
    if (waiter->wake) {
        CloseHandle(waiter->wake);
    }
    give_memory(waiter);
    return 0;
}

BOOL WINAPI RegisterWaitForSingleObject(HANDLE *wait, HANDLE object, WAIT_OR_TIMER function, LPVOID parameter, DWORD milliseconds, DWORD flags) {
    DWORD before = GetLastError();
    DWORD error = ERROR_NOT_ENOUGH_MEMORY;
    Entry *entry;
    *wait = 0;
    if (!object) {
        return answered(before, ERROR_INVALID_PARAMETER);
    }
    entry = new_entry(function, parameter, flags);
    if (!entry) {
        return answered(before, error);
    }
    entry->object = object;
    entry->milliseconds = milliseconds;
    lock_pool();
    entry->waiter = staffed(entry->lane) ? roomy_waiter() : 0;
    if (entry->waiter) {
        *wait = (HANDLE)entry;
        await(entry, now());
        entry->waiter->entries[entry->waiter->count++] = entry;
        SetEvent(entry->waiter->wake);
        error = ERROR_SUCCESS;
    }
    unlock_pool();
    if (error != ERROR_SUCCESS) {
        give_memory(entry);
    }
    return answered(before, error);
}

/* 待つスレッドが対象を待たなくなるまで待ってから外すので、戻った後の合図は登録に取られない。 */
BOOL WINAPI UnregisterWaitEx(HANDLE wait, HANDLE completion) {
    DWORD before = GetLastError();
    Entry *entry = (Entry *)wait;
    Gone gone = {FALSE};
    Promise promise = promised(completion, &gone);
    Waiter *waiter;
    DWORD turn;
    DWORD error;
    if (!entry) {
        return answered(before, ERROR_INVALID_HANDLE);
    }
    lock_pool();
    waiter = entry->waiter;
    turn = waiter->turn;
    entry->spent = TRUE;
    SetEvent(waiter->wake);
    while (waiter->turn == turn) {
        sleep_in_pool(&waiters_turned, INFINITE);
    }
    error = finished(retire(entry, promise), &promise);
    unlock_pool();
    return answered(before, error);
}

BOOL WINAPI UnregisterWait(HANDLE wait) {
    return UnregisterWaitEx(wait, 0);
}
