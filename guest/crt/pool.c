/*
 * スレッドの置き場の、昔からの形の関数 (kernelbase.dll の一部): 裏のスレッドに仕事を頼む kernel32 の QueueUserWorkItem、
 * タイマーの列 (CreateTimerQueue など)、待ちの登録 (RegisterWaitForSingleObject など)。スレッドと期限と待ちは lane.c。測った
 * 決まりは docs/measured/kernel32.md のスレッドの置き場の章、確かめた行は docs/crt.toml。
 *
 * 道は三つ: どの置き場も指さない道 (common_lane)、タイマーのスレッドの道 (WT_EXECUTEINTIMERTHREAD)、待つスレッドの道
 * (WT_EXECUTEINWAITTHREAD)。後の二つはスレッドが一つなので、関数が重ならない。
 */
#include "lane.h"

#define WT_EXECUTEINWAITTHREAD 0x4u
#define WT_EXECUTEONLYONCE 0x8u
#define WT_EXECUTELONGFUNCTION 0x10u
#define WT_EXECUTEINTIMERTHREAD 0x20u

typedef void(WINAPI *WAIT_OR_TIMER)(LPVOID parameter, BOOL timed_out);

/* 登録か列の消し終わりを待つスレッドの覚え。 */
typedef struct {
    BOOL done;
} Gone;

typedef struct Entry Entry;
typedef struct Queue Queue;

/* QueueUserWorkItem の一回の仕事。 */
typedef struct {
    Job job;
    THREAD_START work;
    LPVOID parameter;
} Call;

/* 登録の関数を一回動かす仕事。 */
typedef struct Shot {
    Job job;
    BOOL timed_out;
    /* 登録の、始まっていない仕事の列の次。 */
    struct Shot *next;
} Shot;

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
    /* 一度きりのタイマーが動いたか。 */
    BOOL spent;
    BOOL deleted;
    /* 道に置いたか動いている仕事の数と、始まっていない仕事。 */
    DWORD outstanding;
    Shot *shots;
    Promise promise;
    /* 登録と一緒に取った一回分の仕事と、使っているか。 */
    Shot own;
    BOOL own_used;
    /* タイマー: 期限、間隔、列とその中の次。 */
    Alarm alarm;
    DWORD period;
    Queue *queue;
    Entry *sibling;
    /* 待ち: 対象と時間切れ。 */
    Watch watch;
    DWORD milliseconds;
};

struct Queue {
    Entry *entries;
    BOOL deleted;
    Promise promise;
};

static Lane timer_lane = {.ready = 1u, .most = 1u};
static Lane wait_lane = {.ready = 1u, .most = 1u};
static Queue default_queue;
static volatile DWORD entries_gone;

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

static void drop_shot(Entry *entry, Shot *shot) {
    if (shot == &entry->own) {
        entry->own_used = FALSE;
    } else {
        give_memory(shot);
    }
}

/* 登録 `entry` の始まっていない仕事の列から `shot` を外す。 */
static void unlink_shot(Entry *entry, Shot *shot) {
    Shot **at = &entry->shots;
    while (*at != shot) {
        at = &(*at)->next;
    }
    *at = shot->next;
}

static void run_shot(Job *job) {
    Shot *shot = (Shot *)job;
    Entry *entry = (Entry *)job->owner;
    BOOL timed_out = shot->timed_out;
    unlink_shot(entry, shot);
    drop_shot(entry, shot);
    unlock_pool();
    entry->function(entry->parameter, timed_out);
    lock_pool();
    entry->outstanding--;
    settle(entry);
}

/* 登録の関数を一回動かす仕事を道に置く。仕事を置く記憶が無ければ、前の仕事が残っているのでそれに任せる。 */
static void fire(Entry *entry, BOOL timed_out) {
    Shot *shot = entry->own_used ? (Shot *)take_memory(sizeof(Shot)) : &entry->own;
    if (!shot) {
        return;
    }
    if (shot == &entry->own) {
        entry->own_used = TRUE;
    }
    shot->job.run = run_shot;
    shot->job.owner = entry;
    shot->job.priority = ORDINARY;
    shot->timed_out = timed_out;
    shot->next = entry->shots;
    entry->shots = shot;
    entry->outstanding++;
    append(entry->lane, &shot->job);
    man(entry->lane, FALSE);
}

/* 消した印を付け、始まっていない仕事を外す。動いている仕事が無ければすぐに放す。放したか。 */
static BOOL retire(Entry *entry, Promise promise) {
    BOOL idle;
    while (entry->shots) {
        Shot *shot = entry->shots;
        entry->shots = shot->next;
        withdraw(entry->lane, &shot->job);
        drop_shot(entry, shot);
        entry->outstanding--;
    }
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
            sleep_in_pool(&entries_gone);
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
    return flags & WT_EXECUTEINWAITTHREAD ? &wait_lane : &common_lane;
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

/* ---- 仕事 ---- */

static void run_call(Job *job) {
    Call call = *(Call *)job;
    give_memory(job);
    unlock_pool();
    call.work(call.parameter);
    lock_pool();
}

BOOL WINAPI QueueUserWorkItem(THREAD_START work, LPVOID parameter, DWORD flags) {
    DWORD before = GetLastError();
    DWORD error = ERROR_NOT_ENOUGH_MEMORY;
    Call *call = (Call *)take_memory(sizeof(Call));
    if (!call) {
        return answered(before, error);
    }
    call->job.run = run_call;
    call->job.priority = ORDINARY;
    call->work = work;
    call->parameter = parameter;
    lock_pool();
    if (staffed(&common_lane)) {
        append(&common_lane, &call->job);
        man(&common_lane, flags & WT_EXECUTELONGFUNCTION ? TRUE : FALSE);
        error = ERROR_SUCCESS;
    }
    unlock_pool();
    if (error != ERROR_SUCCESS) {
        give_memory(call);
    }
    return answered(before, error);
}

/* ---- タイマー ---- */

static void expire(void *owner, MILLIS due, MILLIS at) {
    Entry *entry = (Entry *)owner;
    /* 間隔があれば、WT_EXECUTEONLYONCE でも繰り返す (guest/pool.golden の timer.only_once.count)。 */
    if (entry->period) {
        arm(&entry->alarm, next_due(due, entry->period, at));
    } else {
        entry->spent = TRUE;
    }
    fire(entry, TRUE);
}

/* 今から `due` の後と `period` ごとに動くようにする。INFINITE は期限を持たない。 */
static void schedule(Entry *entry, DWORD due, DWORD period) {
    disarm(&entry->alarm);
    entry->period = period;
    if (due != INFINITE) {
        arm(&entry->alarm, now() + due);
    }
}

HANDLE WINAPI CreateTimerQueue(void) {
    DWORD before = GetLastError();
    Queue *queue = (Queue *)take_memory(sizeof(Queue));
    answered(before, queue ? ERROR_SUCCESS : ERROR_NOT_ENOUGH_MEMORY);
    return (HANDLE)queue;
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
        entry->alarm.ring = expire;
        entry->alarm.owner = entry;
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
    disarm(&entry->alarm);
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
            disarm(&entry->alarm);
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

/* 時刻 `at` から待つ、時間切れの時刻。 */
static MILLIS patience(const Entry *entry, MILLIS at) {
    return entry->milliseconds == INFINITE ? NEVER : at + entry->milliseconds;
}

/* 合図か時間切れの仕事を置き、一度きりでなければ待ち続ける。 */
static void answer_wait(void *owner, BOOL timed_out, MILLIS at) {
    Entry *entry = (Entry *)owner;
    if (entry->once) {
        entry->watch.leaving = TRUE;
    } else {
        entry->watch.due = patience(entry, at);
    }
    fire(entry, timed_out);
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
    entry->watch.object = object;
    entry->watch.answer = answer_wait;
    entry->watch.owner = entry;
    entry->milliseconds = milliseconds;
    lock_pool();
    if (staffed(entry->lane) && join(&entry->watch, patience(entry, now()))) {
        *wait = (HANDLE)entry;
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
    DWORD error;
    if (!entry) {
        return answered(before, ERROR_INVALID_HANDLE);
    }
    lock_pool();
    leave(&entry->watch);
    error = finished(retire(entry, promise), &promise);
    unlock_pool();
    return answered(before, error);
}

BOOL WINAPI UnregisterWait(HANDLE wait) {
    return UnregisterWaitEx(wait, 0);
}
