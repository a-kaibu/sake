/*
 * スレッドの置き場の土台 (kernelbase.dll の一部)。Windows では ntdll がユーザーモードで持つ仕組みで、スレッドと待ちは kernel32 の
 * 関数 (CreateThread・WaitForMultipleObjects) で作る。
 *
 * - 道 (Lane): 優先ごとの仕事の列と、それを動かすスレッド。
 * - 見張り (watches): 期限 (Alarm) の来たものを知らせ、どのスレッドもふさがって進まない道にスレッドを足す。
 * - 待つスレッド (waits): 頼まれた対象 (Watch) を 63 個まで一度に待ち、合図か時間切れを知らせる。
 */
#include "lane.h"

/* どの置き場も指さない仕事の道のスレッドが、進まない間も待たずに増える数、進まないと見なす時間、全ての数の上限 (Windows の既定の上限は 500)。 */
#define READY_THREADS 4u
#define STALLED_MILLIS 10u
#define MOST_THREADS 500u

struct Watcher {
    Watcher *next;
    HANDLE wake;
    Watch *watches[WATCHES];
    DWORD count;
};

volatile DWORD pool_lock;
Lane common_lane = {.ready = READY_THREADS, .most = MOST_THREADS};
/* 期限の順の列。 */
static Alarm *alarms;
/* 見張る道 (common_lane から始まる)。 */
static BOOL watching;
static volatile DWORD watch_wake;
static Watcher *watchers;
static volatile DWORD watchers_turned;
/* timeGetTime を 64 ビットに伸ばした時刻。 */
static MILLIS clock_now;

void lock_pool(void) {
    AcquireSRWLockExclusive(&pool_lock);
}

void unlock_pool(void) {
    ReleaseSRWLockExclusive(&pool_lock);
}

static void doze(volatile DWORD *variable, DWORD milliseconds) {
    SleepConditionVariableSRW(variable, &pool_lock, milliseconds, 0);
}

void sleep_in_pool(volatile DWORD *variable) {
    doze(variable, INFINITE);
}

LPVOID take_memory(DWORD size) {
    return HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, size);
}

void give_memory(LPVOID block) {
    HeapFree(GetProcessHeap(), 0, block);
}

/* 前に見た時刻 `before` の後で時計が `ticks` を指すときの、64 ビットの時刻。 */
static MILLIS extended(MILLIS before, DWORD ticks) {
    return before + (DWORD)(ticks - (DWORD)before);
}

MILLIS now(void) {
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
MILLIS next_due(MILLIS due, DWORD period, MILLIS at) {
    return due + period > at ? due + period : at + period;
}

/* 閉じてよいスレッドを一つ始める。始められたか。 */
static BOOL start_thread(THREAD_START start, LPVOID parameter) {
    HANDLE thread = CreateThread(0, 0, start, parameter, 0, 0);
    return thread ? CloseHandle(thread) : FALSE;
}

/* ---- 道 ---- */

/* 仕事 `job` を、優先の列の終わりに並べる。 */
void append(Lane *lane, Job *job) {
    job->next = 0;
    if (lane->first[job->priority]) {
        lane->last[job->priority]->next = job;
    } else {
        lane->first[job->priority] = job;
    }
    lane->last[job->priority] = job;
    lane->queued++;
}

/* 始まっていない仕事 `job` を列から外す。並んでいたか。 */
BOOL withdraw(Lane *lane, const Job *job) {
    Job *before = 0;
    Job *at = lane->first[job->priority];
    while (at && at != job) {
        before = at;
        at = at->next;
    }
    if (!at) {
        return FALSE;
    }
    if (before) {
        before->next = at->next;
    } else {
        lane->first[job->priority] = at->next;
    }
    if (lane->last[job->priority] == at) {
        lane->last[job->priority] = before;
    }
    lane->queued--;
    return TRUE;
}

static Job *take_job(Lane *lane) {
    DWORD priority;
    for (priority = 0; priority < PRIORITIES; priority++) {
        Job *job = lane->first[priority];
        if (job) {
            lane->first[priority] = job->next;
            lane->queued--;
            return job;
        }
    }
    return 0;
}

static DWORD WINAPI watches(LPVOID parameter);

/* 道のスレッドの上限。 */
DWORD limit(const Lane *lane) {
    return lane->most > lane->least ? lane->most : lane->least;
}

/* 仕事を取るスレッドが足りず、まだ増やせるか。 */
static BOOL short_handed(const Lane *lane) {
    return !lane->closed && lane->queued > lane->idle && lane->threads < limit(lane);
}

/* スレッドが足りなければ、進まない間に足すように見張りを起こす。 */
static void call_watch(const Lane *lane) {
    if (short_handed(lane)) {
        WakeConditionVariable(&watch_wake);
    }
}

/* 閉じた道から全ての物とスレッドが去っていれば、放す。 */
static void settle_lane(Lane *lane) {
    Lane *before = &common_lane;
    if (!lane->closed || lane->users || lane->threads) {
        return;
    }
    while (before->beside != lane) {
        before = before->beside;
    }
    before->beside = lane->beside;
    give_memory(lane);
}

static DWORD WINAPI works(LPVOID parameter) {
    Lane *lane = (Lane *)parameter;
    lock_pool();
    while (!lane->closed && lane->threads <= limit(lane)) {
        Job *job = take_job(lane);
        if (!job) {
            lane->idle++;
            sleep_in_pool(&lane->wake);
            lane->idle--;
            continue;
        }
        lane->moved = now();
        call_watch(lane);
        job->run(job);
    }
    lane->threads--;
    settle_lane(lane);
    unlock_pool();
    return 0;
}

/* 道にスレッドを一つ足す。足せたか。 */
BOOL grow(Lane *lane) {
    lane->moved = now();
    if (!start_thread(works, lane)) {
        return FALSE;
    }
    lane->threads++;
    return TRUE;
}

/* 仕事を道に置いた後で、動かすスレッドを用意する。`eager` なら進まないかを見ずに足す。 */
void man(Lane *lane, BOOL eager) {
    if (short_handed(lane) && (eager || lane->threads < lane->ready)) {
        grow(lane);
    } else {
        WakeConditionVariable(&lane->wake);
        call_watch(lane);
    }
}

/* 道に少なくとも一つのスレッドと、見張りのスレッドがあるか (無ければ始める)。閉じた道と上限が 0 の道は、スレッドが要らない。 */
BOOL staffed(Lane *lane) {
    if (!watching) {
        watching = start_thread(watches, 0);
    }
    return watching && (lane->closed || lane->threads || limit(lane) == 0 || grow(lane));
}

/* 上限か下限を変えるか、閉じた後で、余ったスレッドを終わらせ、足りなければ増やす。 */
void resize(Lane *lane) {
    WakeAllConditionVariable(&lane->wake);
    if (short_handed(lane)) {
        grow(lane);
    }
}

/* 0 で埋めた道を、見張る道に加える。 */
void open_lane(Lane *lane) {
    lane->ready = READY_THREADS;
    lane->most = MOST_THREADS;
    lane->beside = common_lane.beside;
    common_lane.beside = lane;
}

/* 道を使う物が一つ去った。 */
void leave_lane(Lane *lane) {
    lane->users--;
    settle_lane(lane);
}

/* ---- 期限 ---- */

void disarm(Alarm *alarm) {
    Alarm **at = &alarms;
    if (!alarm->armed) {
        return;
    }
    while (*at != alarm) {
        at = &(*at)->later;
    }
    *at = alarm->later;
    alarm->armed = FALSE;
}

/* 列に無い `alarm` を期限 `due` で待たせる。同じ期限なら、先に待ったものの後。 */
void arm(Alarm *alarm, MILLIS due) {
    Alarm **at = &alarms;
    alarm->due = due;
    while (*at && (*at)->due <= due) {
        at = &(*at)->later;
    }
    alarm->later = *at;
    *at = alarm;
    alarm->armed = TRUE;
    WakeConditionVariable(&watch_wake);
}

/* 進まない道にスレッドを足し、次に見るまでの長さを返す。 */
static DWORD relieve(MILLIS at) {
    DWORD wait = INFINITE;
    Lane *lane;
    for (lane = &common_lane; lane; lane = lane->beside) {
        if (short_handed(lane) && span(at, lane->moved + STALLED_MILLIS) == 0) {
            grow(lane);
        }
        if (short_handed(lane)) {
            DWORD stalled = span(at, lane->moved + STALLED_MILLIS);
            wait = stalled < wait ? stalled : wait;
        }
    }
    return wait;
}

static DWORD WINAPI watches(LPVOID parameter) {
    (void)parameter;
    lock_pool();
    for (;;) {
        MILLIS at = now();
        DWORD wait;
        while (alarms && alarms->due <= at) {
            Alarm *alarm = alarms;
            disarm(alarm);
            alarm->ring(alarm->owner, alarm->due, at);
        }
        wait = relieve(at);
        if (alarms) {
            DWORD next = span(at, alarms->due);
            wait = next < wait ? next : wait;
        }
        doze(&watch_wake, wait);
    }
}

/* ---- 対象を待つ ---- */

/* もう待たない対象を詰める。 */
static void compact(Watcher *watcher) {
    DWORD kept = 0;
    DWORD i;
    for (i = 0; i < watcher->count; i++) {
        Watch *watch = watcher->watches[i];
        if (watch->leaving) {
            watch->watcher = 0;
        } else {
            watcher->watches[kept++] = watch;
        }
    }
    watcher->count = kept;
    WakeAllConditionVariable(&watchers_turned);
}

/* 時刻の過ぎた対象を、待たずに見る。合図を取ったか。 */
static BOOL takes_signal(const Watch *watch) {
    return (WaitForMultipleObjects(1u, &watch->object, FALSE, 0) & ~WAIT_ABANDONED_0) == 0;
}

static DWORD WINAPI waits(LPVOID parameter) {
    Watcher *watcher = (Watcher *)parameter;
    Watch *asked[WATCHES];
    HANDLE objects[WATCHES + 1u];
    objects[0] = watcher->wake;
    lock_pool();
    for (;;) {
        MILLIS at = now();
        MILLIS first = NEVER;
        DWORD count;
        DWORD answer;
        DWORD i;
        compact(watcher);
        count = watcher->count;
        for (i = 0; i < count; i++) {
            Watch *watch = watcher->watches[i];
            asked[i] = watch;
            objects[i + 1u] = watch->object;
            first = watch->due < first ? watch->due : first;
        }
        unlock_pool();
        answer = WaitForMultipleObjects(count + 1u, objects, FALSE, first == NEVER ? INFINITE : span(at, first));
        if (answer == WAIT_FAILED) {
            CrtUnsupported("RegisterWaitForSingleObject", "待てない対象か、登録の間に閉じた対象");
        }
        lock_pool();
        at = now();
        answer &= ~WAIT_ABANDONED_0;
        if (answer - 1u < count) {
            asked[answer - 1u]->answer(asked[answer - 1u]->owner, FALSE, at);
        }
        for (i = 0; i < count; i++) {
            if (!asked[i]->leaving && asked[i]->due <= at) {
                asked[i]->answer(asked[i]->owner, !takes_signal(asked[i]), at);
            }
        }
    }
}

/* 空きのある待つスレッド。無ければ始める。始められなければ NULL。 */
static Watcher *roomy_watcher(void) {
    Watcher *watcher;
    for (watcher = watchers; watcher; watcher = watcher->next) {
        if (watcher->count < WATCHES) {
            return watcher;
        }
    }
    watcher = (Watcher *)take_memory(sizeof(Watcher));
    if (!watcher) {
        return 0;
    }
    watcher->wake = CreateEventA(0, FALSE, FALSE, 0);
    if (watcher->wake && start_thread(waits, watcher)) {
        watcher->next = watchers;
        watchers = watcher;
        return watcher;
    }
    if (watcher->wake) {
        CloseHandle(watcher->wake);
    }
    give_memory(watcher);
    return 0;
}

/* 待つスレッドに無い `watch` の対象を、時刻 `due` まで待たせる。待つスレッドを始められたか。 */
BOOL join(Watch *watch, MILLIS due) {
    Watcher *watcher = roomy_watcher();
    if (!watcher) {
        return FALSE;
    }
    watch->due = due;
    watch->leaving = FALSE;
    watch->watcher = watcher;
    watcher->watches[watcher->count++] = watch;
    SetEvent(watcher->wake);
    return TRUE;
}

/* 待つスレッドが対象を待たなくなるまで待つので、戻った後の合図は取られない。待つ間に合図が来ていれば、answer が呼ばれている。 */
void leave(Watch *watch) {
    while (watch->watcher) {
        watch->leaving = TRUE;
        SetEvent(watch->watcher->wake);
        sleep_in_pool(&watchers_turned);
    }
}
