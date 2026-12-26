/*
 * スレッドの置き場の、新しい形の関数 (kernelbase.dll の一部): 仕事 (CreateThreadpoolWork)、タイマー
 * (CreateThreadpoolTimer)、待ち (CreateThreadpoolWait)、一度きりの仕事 (TrySubmitThreadpoolCallback)、自分の置き場
 * (CreateThreadpool)、まとめて片付ける組 (CreateThreadpoolCleanupGroup)、動いている関数の中から使う関数
 * (CallbackMayRunLong など)。スレッドと期限と待ちは lane.c。測った決まりは docs/measured/kernel32.md の新しい形のスレッドの
 * 置き場の章。
 *
 * 物 (Object) は、始まっていない回数 (pending) と動いている関数の数 (running) を持つ。道には物ごとに一つだけ並び、一回
 * 動かすたびに残りがあれば列の終わりへ並び直す。
 */
#include "lane.h"

#define ERROR_TOO_MANY_THREADS 565u
#define STATUS_INVALID_PARAMETER 0xC000000Du
#define STATUS_THREADPOOL_HANDLE_EXCEPTION 0xC000070Au
#define EXCEPTION_NONCONTINUABLE 1u
#define GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS 4u
#define WAIT_OBJECT_0 0u
#define WAIT_TIMEOUT 0x102u

/* 環境のフラグ: 長い関数と、残るスレッド (どのスレッドも残るので、答えを変えない)。 */
#define ENVIRON_LONG 1u
#define ENVIRON_PERSISTENT 2u

/* 期限の単位 (100 ナノ秒) の、1 ミリ秒の数。 */
#define UNITS_PER_MILLI 10000u

typedef long long LONGLONG;
typedef struct Object Object;
typedef struct Group Group;
typedef struct Instance Instance;
typedef struct CRITICAL_SECTION CRITICAL_SECTION;

typedef void(WINAPI *SIMPLE_CALLBACK)(Instance *instance, LPVOID context);
typedef void(WINAPI *WORK_CALLBACK)(Instance *instance, LPVOID context, Object *object);
typedef void(WINAPI *WAIT_CALLBACK)(Instance *instance, LPVOID context, Object *object, DWORD result);
typedef void(WINAPI *CANCEL_CALLBACK)(LPVOID context, LPVOID cleanup);
typedef void(WINAPI *IO_CALLBACK)(Instance *instance, LPVOID context, LPVOID overlapped, DWORD result, DWORD bytes, Object *io);
typedef void(WINAPI *COMPLETION)(DWORD error, DWORD bytes, LPVOID overlapped);

/* OVERLAPPED の初めの欄 (済んだ読み書きの NTSTATUS)。 */
typedef struct {
    DWORD internal;
} IOSTATUS;

/* TP_CALLBACK_ENVIRON。priority から後は、版 2 から持つ (guest/tpwork.golden の work.v0.priority3・work.v1・work.v2.priority3)。 */
typedef struct {
    DWORD version;
    Lane *pool;
    Group *group;
    CANCEL_CALLBACK cancel;
    LPVOID library;
    LPVOID activation;
    SIMPLE_CALLBACK finalize;
    DWORD flags;
    DWORD priority;
    DWORD size;
} ENVIRON;

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);
IMPORT void WINAPI GetSystemTimeAsFileTime(LONGLONG *time);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, DWORD count, DWORD *previous);
IMPORT BOOL WINAPI FreeLibrary(HANDLE library);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, LPVOID address, HANDLE *library);
/* 待ちに置けないハンドルの状態 (0 なら置ける)。 */
IMPORT DWORD WINAPI WaitRefusal(HANDLE object);
void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);

IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *bytes, DWORD *key, IOSTATUS **overlapped, DWORD milliseconds);

/* 済んだ待ちや読み書きの、関数へ渡す一回分の答え。`bytes` と `overlapped` は読み書きだけが使う。 */
typedef struct Answer {
    struct Answer *next;
    DWORD result;
    DWORD bytes;
    IOSTATUS *overlapped;
} Answer;

/* IO は CreateThreadpoolIo の物、BOUND は BindIoCompletionCallback の関数ごとの物 (閉じない)。 */
typedef enum { SIMPLE, WORK, TIMER, WAIT, IO, BOUND } Kind;

struct Object {
    Kind kind;
    union {
        SIMPLE_CALLBACK simple;
        WORK_CALLBACK work;
        WAIT_CALLBACK wait;
        IO_CALLBACK io;
        COMPLETION bound;
    } function;
    LPVOID context;
    Lane *lane;
    BOOL lengthy;
    SIMPLE_CALLBACK finalize;
    HANDLE library;
    /* 組と、その中の次と、片付けるときに呼ぶ関数。 */
    Group *group;
    Object *sibling;
    CANCEL_CALLBACK cancel;
    Job job;
    DWORD pending;
    DWORD running;
    /* 静かになった (始まっていないものも動いているものも無い) ときに起こす。 */
    volatile DWORD quiet;
    /* 閉じたか (静かになれば放す) と、組が片付けているか (組が放す)。 */
    BOOL closed;
    BOOL held;
    /* タイマー: 期限、間隔、置かれているか。 */
    Alarm alarm;
    DWORD period;
    BOOL set;
    /* 待ち: 対象、関数へまだ渡していない答え (済んだ順)、次に済んだときに使う答えの置き場。 */
    Watch watch;
    Answer *answers;
    Answer *spare;
    /* 読み書き: 始めると知らされてまだ済んでいない数と、そのうち待つ側が取り消して、済んでも関数を呼ばない数。 */
    DWORD expected;
    DWORD discard;
    /* BindIoCompletionCallback の次の物。 */
    Object *next_bound;
};

struct Group {
    Object *members;
};

/* 動いている一つの関数。 */
struct Instance {
    Object *object;
    Lane *lane;
    /* CallbackMayRunLong と DisassociateCurrentThreadFromCallback を呼んだか。 */
    BOOL lengthy;
    BOOL apart;
    /* 戻った後にすること。 */
    CRITICAL_SECTION *section;
    HANDLE mutex;
    HANDLE semaphore;
    DWORD count;
    HANDLE event;
    HANDLE library;
};

/* 使えない引数を例外で知らせる (続けられる)。 */
static void refuse(void) {
    SetLastError(ERROR_INVALID_PARAMETER);
    RaiseException(STATUS_INVALID_PARAMETER, 0, 0, 0);
}

/* `value` が NULL でないか。NULL なら例外で知らせる。 */
static BOOL given(const void *value) {
    if (!value) {
        refuse();
    }
    return value != 0;
}

/* ---- 物 ---- */

static BOOL is_quiet(const Object *object) {
    return !object->pending && !object->running && !object->expected;
}

/* 関数が戻った後にすること (Windows の文書の順)。 */
static void returned(const Instance *instance) {
    if (instance->section) {
        LeaveCriticalSection(instance->section);
    }
    if (instance->mutex) {
        ReleaseMutex(instance->mutex);
    }
    if (instance->semaphore) {
        ReleaseSemaphore(instance->semaphore, instance->count, 0);
    }
    if (instance->event) {
        SetEvent(instance->event);
    }
    if (instance->library) {
        FreeLibrary(instance->library);
    }
}

static void unlink_member(Object *object) {
    Object **at = &object->group->members;
    while (*at != object) {
        at = &(*at)->sibling;
    }
    *at = object->sibling;
}

/* 答えの置き場を、次の待ちのために残すか放す。 */
static void drop_answer(Object *wait, Answer *answer) {
    if (wait->spare) {
        give_memory(answer);
    } else {
        wait->spare = answer;
    }
}

/* 先に済んだ答えを取り出して `taken` へ写す。 */
static void take_answer(Object *object, Answer *taken) {
    Answer *answer = object->answers;
    taken->result = answer->result;
    taken->bytes = answer->bytes;
    taken->overlapped = answer->overlapped;
    object->answers = answer->next;
    drop_answer(object, answer);
}

/* 答えを列の終わりに足して、一回分を頼む。 */
static void submit(Object *object);
static void answer_with(Object *object, Answer *answer) {
    Answer **last = &object->answers;
    while (*last) {
        last = &(*last)->next;
    }
    answer->next = 0;
    *last = answer;
    submit(object);
}

/* 静かな物を放す。錠を持って呼び、持って戻る。終わりの関数は、放すスレッドが錠の外で呼ぶ。 */
static void release(Object *object, BOOL cancelled, LPVOID cleanup) {
    if (object->group) {
        unlink_member(object);
    }
    unlock_pool();
    if (cancelled && object->cancel) {
        object->cancel(object->context, cleanup);
    }
    if (object->finalize) {
        Instance instance = {.object = object, .lane = object->lane};
        object->finalize(&instance, object->context);
        returned(&instance);
    }
    if (object->library) {
        FreeLibrary(object->library);
    }
    lock_pool();
    leave_lane(object->lane);
    if (object->spare) {
        give_memory(object->spare);
    }
    give_memory(object);
}

/* 静かになったことを知らせ、閉じた物なら放す。 */
static void settle_object(Object *object) {
    if (!is_quiet(object)) {
        return;
    }
    WakeAllConditionVariable(&object->quiet);
    if (object->closed && !object->held && !object->discard) {
        release(object, FALSE, 0);
    }
}

/* 物を道の列の終わりに並べ、動かすスレッドを用意する。閉じた道では並ぶだけで、動かない。 */
static void line_up(Object *object) {
    append(object->lane, &object->job);
    if (!object->lane->closed) {
        man(object->lane, object->lengthy);
    }
}

/* 一回分を頼む。 */
static void submit(Object *object) {
    if (object->pending++ == 0) {
        line_up(object);
    }
}

static void run_object(Job *job) {
    Object *object = (Object *)job->owner;
    Instance instance = {.object = object, .lane = object->lane, .lengthy = object->lengthy};
    Answer taken;
    taken.result = 0;
    taken.bytes = 0;
    taken.overlapped = 0;
    if (object->kind == WAIT || object->kind == IO || object->kind == BOUND) {
        take_answer(object, &taken);
    }
    object->running++;
    if (--object->pending) {
        line_up(object);
    }
    unlock_pool();
    switch (object->kind) {
    case SIMPLE:
        object->function.simple(&instance, object->context);
        break;
    case WORK:
    case TIMER:
        object->function.work(&instance, object->context, object);
        break;
    case WAIT:
        object->function.wait(&instance, object->context, object, taken.result);
        break;
    case IO:
        object->function.io(&instance, object->context, taken.overlapped, taken.result, taken.bytes, object);
        break;
    case BOUND:
        object->function.bound(taken.result, taken.bytes, taken.overlapped);
        break;
    }
    returned(&instance);
    lock_pool();
    if (!instance.apart) {
        object->running--;
        settle_object(object);
    }
}

/* 始まっていない分を取り消す。済んでいない読み書きは、済んでも関数を呼ばない (guest/tpio.golden の wait.cancelling)。 */
static void cancel_pending(Object *object) {
    if (object->pending) {
        object->pending = 0;
        withdraw(object->lane, &object->job);
    }
    while (object->answers) {
        Answer dropped;
        take_answer(object, &dropped);
    }
    object->discard += object->expected;
    object->expected = 0;
}

/* 期限も対象も待たないようにする。 */
static void stop(Object *object) {
    disarm(&object->alarm);
    object->set = FALSE;
    leave(&object->watch);
}

/* 環境が受けられるか。受けられなければ、例外か最後のエラーで知らせる。 */
static BOOL acceptable(const ENVIRON *environ) {
    if (!environ) {
        return TRUE;
    }
    if (environ->flags & ~(ENVIRON_LONG | ENVIRON_PERSISTENT)) {
        refuse();
        return FALSE;
    }
    if (environ->version > 1u && environ->priority >= PRIORITIES) {
        SetLastError(ERROR_INVALID_PARAMETER);
        return FALSE;
    }
    if (environ->activation) {
        CrtUnsupported("CreateThreadpoolWork", "環境に渡したアクティベーション コンテキスト");
    }
    return TRUE;
}

/* 組の終わりに加える。 */
static void enlist(Object *object, Group *group) {
    Object **at = &group->members;
    while (*at) {
        at = &(*at)->sibling;
    }
    *at = object;
    object->group = group;
}

/* 物を作り、錠を持って返す (作れなければ、錠を持たずに NULL)。最後のエラーは `before` に戻す。 */
static Object *new_object(Kind kind, const void *function, LPVOID context, const ENVIRON *environ) {
    DWORD before = GetLastError();
    Object *object;
    if (!given(function) || !acceptable(environ)) {
        return 0;
    }
    object = (Object *)take_memory(sizeof(Object));
    if (!object) {
        SetLastError(ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    object->kind = kind;
    object->function.simple = (SIMPLE_CALLBACK)function;
    object->context = context;
    object->lane = &common_lane;
    object->job.run = run_object;
    object->job.owner = object;
    object->job.priority = ORDINARY;
    if (environ) {
        object->lane = environ->pool ? environ->pool : &common_lane;
        object->lengthy = environ->flags & ENVIRON_LONG;
        object->finalize = environ->finalize;
        object->cancel = environ->cancel;
        object->job.priority = environ->version > 1u ? environ->priority : ORDINARY;
        if (environ->library) {
            GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, environ->library, &object->library);
        }
    }
    lock_pool();
    if (!staffed(object->lane)) {
        unlock_pool();
        if (object->library) {
            FreeLibrary(object->library);
        }
        give_memory(object);
        SetLastError(ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    object->lane->users++;
    if (environ && environ->group) {
        enlist(object, environ->group);
    }
    SetLastError(before);
    return object;
}

/* 新しい物の錠を手放して返す。 */
static Object *handed(Object *object) {
    if (object) {
        unlock_pool();
    }
    return object;
}

/* 静かになるまで待つ。`cancel` なら、始まっていない分と期限を取り消してから。 */
static void wait_quiet(Object *object, BOOL cancel) {
    DWORD before = GetLastError();
    lock_pool();
    if (cancel) {
        stop(object);
        cancel_pending(object);
    }
    while (!is_quiet(object)) {
        sleep_in_pool(&object->quiet);
    }
    unlock_pool();
    SetLastError(before);
}

/* 閉じる。始まっていない分は全て動いてから放す。 */
static void close_object(Object *object) {
    DWORD before = GetLastError();
    lock_pool();
    stop(object);
    object->closed = TRUE;
    settle_object(object);
    unlock_pool();
    SetLastError(before);
}

/* ---- 仕事 ---- */

Object *WINAPI CreateThreadpoolWork(WORK_CALLBACK function, LPVOID context, const ENVIRON *environ) {
    return handed(new_object(WORK, (const void *)function, context, environ));
}

void WINAPI SubmitThreadpoolWork(Object *work) {
    DWORD before = GetLastError();
    if (!given(work)) {
        return;
    }
    lock_pool();
    submit(work);
    unlock_pool();
    SetLastError(before);
}

void WINAPI WaitForThreadpoolWorkCallbacks(Object *work, BOOL cancel) {
    if (given(work)) {
        wait_quiet(work, cancel);
    }
}

void WINAPI CloseThreadpoolWork(Object *work) {
    if (given(work)) {
        close_object(work);
    }
}

BOOL WINAPI TrySubmitThreadpoolCallback(SIMPLE_CALLBACK function, LPVOID context, const ENVIRON *environ) {
    DWORD before = GetLastError();
    Object *object = new_object(SIMPLE, (const void *)function, context, environ);
    if (!object) {
        return FALSE;
    }
    object->closed = TRUE;
    submit(object);
    handed(object);
    SetLastError(before);
    return TRUE;
}

/* ---- タイマー ---- */

/* 上の桁の余り `rest` (UNITS_PER_MILLI より小さい) に 16 ビットの桁 `next` を続けて割った、16 ビットの商。余りを次の桁へ残す。 */
static DWORD digit(DWORD *rest, DWORD next) {
    DWORD part = *rest << 16 | next;
    DWORD made = part / UNITS_PER_MILLI;
    *rest = part - made * UNITS_PER_MILLI;
    return made;
}

/* 100 ナノ秒の数 `units` のミリ秒 (端数は切り上げ)。16 ビットずつ割るので、どの桁の割り算も 32 ビットに収まる。 */
static MILLIS milliseconds_of(MILLIS units) {
    MILLIS made = 0;
    DWORD rest = 0;
    int shift;
    for (shift = 48; shift >= 0; shift -= 16) {
        made = made << 16 | digit(&rest, (DWORD)(units >> shift) & 0xFFFFu);
    }
    return rest ? made + 1u : made;
}

/* 期限 `due` (負なら今からの長さ、正なら 1601 年からの時刻) までのミリ秒。 */
static MILLIS until(LONGLONG due) {
    LONGLONG clock;
    if (due <= 0) {
        return milliseconds_of(0ull - (MILLIS)due);
    }
    GetSystemTimeAsFileTime(&clock);
    return due <= clock ? 0 : milliseconds_of((MILLIS)due - (MILLIS)clock);
}

static void ring(void *owner, MILLIS due, MILLIS at) {
    Object *timer = (Object *)owner;
    if (timer->period) {
        arm(&timer->alarm, next_due(due, timer->period, at));
    }
    submit(timer);
}

Object *WINAPI CreateThreadpoolTimer(WORK_CALLBACK function, LPVOID context, const ENVIRON *environ) {
    Object *timer = new_object(TIMER, (const void *)function, context, environ);
    if (timer) {
        timer->alarm.ring = ring;
        timer->alarm.owner = timer;
    }
    return handed(timer);
}

/* `window` は、省電力のために Windows が遅らせてよい長さ。遅らせないので見ない。 */
BOOL WINAPI SetThreadpoolTimerEx(Object *timer, const LONGLONG *due, DWORD period, DWORD window) {
    DWORD before = GetLastError();
    BOOL armed;
    MILLIS wait;
    (void)window;
    if (!given(timer)) {
        return FALSE;
    }
    wait = due ? until(*due) : 0;
    lock_pool();
    armed = timer->alarm.armed;
    disarm(&timer->alarm);
    timer->set = due != 0;
    timer->period = period;
    if (due) {
        arm(&timer->alarm, now() + wait);
    }
    unlock_pool();
    SetLastError(before);
    return armed;
}

void WINAPI SetThreadpoolTimer(Object *timer, const LONGLONG *due, DWORD period, DWORD window) {
    SetThreadpoolTimerEx(timer, due, period, window);
}

BOOL WINAPI IsThreadpoolTimerSet(Object *timer) {
    return given(timer) ? timer->set : FALSE;
}

void WINAPI WaitForThreadpoolTimerCallbacks(Object *timer, BOOL cancel) {
    if (given(timer)) {
        wait_quiet(timer, cancel);
    }
}

void WINAPI CloseThreadpoolTimer(Object *timer) {
    if (given(timer)) {
        close_object(timer);
    }
}

/* ---- 待ち ---- */

static void answer_object(void *owner, BOOL timed_out, MILLIS at) {
    Object *wait = (Object *)owner;
    Answer *answer = wait->spare;
    (void)at;
    wait->watch.leaving = TRUE;
    wait->set = FALSE;
    answer->result = timed_out ? WAIT_TIMEOUT : WAIT_OBJECT_0;
    wait->spare = 0;
    answer_with(wait, answer);
}

Object *WINAPI CreateThreadpoolWait(WAIT_CALLBACK function, LPVOID context, const ENVIRON *environ) {
    Object *wait = new_object(WAIT, (const void *)function, context, environ);
    if (wait) {
        wait->watch.answer = answer_object;
        wait->watch.owner = wait;
    }
    return handed(wait);
}

/* 待ちの NULL は、Windows と同じに読むアクセス違反になる。 */
BOOL WINAPI SetThreadpoolWaitEx(Object *wait, HANDLE object, const LONGLONG *due, LPVOID reserved) {
    DWORD before = GetLastError();
    WAIT_CALLBACK function = *(WAIT_CALLBACK volatile *)&wait->function.wait;
    BOOL was;
    MILLIS patience;
    if (reserved) {
        CrtUnsupported("SetThreadpoolWaitEx", "NULL でない Reserved");
    }
    if (object) {
        DWORD refusal = WaitRefusal(object);
        if (refusal) {
            const DWORD told[5] = {refusal, (DWORD)object, (DWORD)wait, 0, (DWORD)function};
            RaiseException(STATUS_THREADPOOL_HANDLE_EXCEPTION, EXCEPTION_NONCONTINUABLE, 5u, told);
        }
    }
    patience = due ? until(*due) : 0;
    lock_pool();
    leave(&wait->watch);
    was = wait->set;
    wait->set = object != 0;
    if (object) {
        wait->watch.object = object;
        if (!wait->spare) {
            wait->spare = (Answer *)take_memory(sizeof(Answer));
        }
        if (!wait->spare || !join(&wait->watch, due ? now() + patience : NEVER)) {
            CrtUnsupported("SetThreadpoolWait", "対象を待つ記憶かスレッドが取れない");
        }
    }
    unlock_pool();
    SetLastError(before);
    return was;
}

void WINAPI SetThreadpoolWait(Object *wait, HANDLE object, const LONGLONG *due) {
    SetThreadpoolWaitEx(wait, object, due, 0);
}

void WINAPI WaitForThreadpoolWaitCallbacks(Object *wait, BOOL cancel) {
    if (given(wait)) {
        wait_quiet(wait, cancel);
    }
}

void WINAPI CloseThreadpoolWait(Object *wait) {
    /* NULL は、Windows と同じに読むアクセス違反になる。 */
    (void)*(volatile Kind *)&wait->kind;
    close_object(wait);
}

/* ---- 自分の置き場 ---- */

Lane *WINAPI CreateThreadpool(LPVOID reserved) {
    DWORD before = GetLastError();
    Lane *pool;
    if (reserved) {
        refuse();
        return 0;
    }
    pool = (Lane *)take_memory(sizeof(Lane));
    if (!pool) {
        SetLastError(ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    lock_pool();
    open_lane(pool);
    unlock_pool();
    SetLastError(before);
    return pool;
}

/* 閉じた置き場は、並んだ仕事も後から頼まれた仕事も始めない (guest/tpwork.golden の closed.queued・closed.later)。 */
void WINAPI CloseThreadpool(Lane *pool) {
    DWORD before = GetLastError();
    if (!given(pool)) {
        return;
    }
    lock_pool();
    pool->closed = TRUE;
    pool->users++;
    resize(pool);
    leave_lane(pool);
    unlock_pool();
    SetLastError(before);
}

void WINAPI SetThreadpoolThreadMaximum(Lane *pool, DWORD most) {
    DWORD before = GetLastError();
    if (!given(pool)) {
        return;
    }
    if (most == 0) {
        CrtUnsupported("SetThreadpoolThreadMaximum", "0 の上限 (残っているスレッドの数で、動く数が変わる)");
    }
    lock_pool();
    pool->most = most;
    resize(pool);
    unlock_pool();
    SetLastError(before);
}

BOOL WINAPI SetThreadpoolThreadMinimum(Lane *pool, DWORD least) {
    DWORD before = GetLastError();
    BOOL made = TRUE;
    if (!given(pool)) {
        return FALSE;
    }
    lock_pool();
    pool->least = least;
    while (made && pool->threads < least) {
        made = grow(pool);
    }
    resize(pool);
    unlock_pool();
    SetLastError(made ? before : ERROR_NOT_ENOUGH_MEMORY);
    return made;
}

/* ---- 組 ---- */

Group *WINAPI CreateThreadpoolCleanupGroup(void) {
    DWORD before = GetLastError();
    Group *group = (Group *)take_memory(sizeof(Group));
    SetLastError(group ? before : ERROR_NOT_ENOUGH_MEMORY);
    return group;
}

/* まだ片付け始めていない一員 (作った順の先頭)。 */
static Object *unheld(const Group *group) {
    Object *object = group->members;
    while (object && object->held) {
        object = object->sibling;
    }
    return object;
}

/*
 * 全ての一員を止めてから、作った順に静かになるのを待って放す。取り消しの関数は、`cancel` によらず、閉じていなかった物の全てに
 * 呼ぶ (guest/tpgroup.golden の group.cancelled)。
 */
void WINAPI CloseThreadpoolCleanupGroupMembers(Group *group, BOOL cancel, LPVOID cleanup) {
    DWORD before = GetLastError();
    Object *object;
    if (!given(group)) {
        return;
    }
    lock_pool();
    while ((object = unheld(group)) != 0) {
        if (object->expected || object->discard) {
            CrtUnsupported("CloseThreadpoolCleanupGroupMembers", "済んでいない読み書きのある物");
        }
        object->held = TRUE;
        stop(object);
        if (cancel) {
            cancel_pending(object);
        }
    }
    while ((object = group->members) != 0) {
        while (!is_quiet(object)) {
            sleep_in_pool(&object->quiet);
        }
        release(object, !object->closed, cleanup);
    }
    unlock_pool();
    SetLastError(before);
}

void WINAPI CloseThreadpoolCleanupGroup(Group *group) {
    DWORD before = GetLastError();
    if (!given(group)) {
        return;
    }
    if (group->members) {
        CrtUnsupported("CloseThreadpoolCleanupGroup", "物の残る組");
    }
    give_memory(group);
    SetLastError(before);
}

/* ---- 動いている関数の中から ---- */

/* 戻った後にすることを一つ覚える。同じ種類は一度だけ。覚えたか。 */
static BOOL promise(const Instance *instance, HANDLE *kept, HANDLE object) {
    if (!instance || *kept) {
        refuse();
        return FALSE;
    }
    *kept = object;
    return TRUE;
}

/* 続けて使うスレッドが他にあるか、足せれば TRUE。 */
BOOL WINAPI CallbackMayRunLong(Instance *instance) {
    DWORD before = GetLastError();
    BOOL spare;
    if (!instance || instance->lengthy) {
        refuse();
        return FALSE;
    }
    instance->lengthy = TRUE;
    lock_pool();
    spare = instance->lane->idle || instance->lane->threads < limit(instance->lane);
    if (spare && instance->lane->queued && !instance->lane->closed) {
        man(instance->lane, TRUE);
    }
    unlock_pool();
    SetLastError(spare ? before : ERROR_TOO_MANY_THREADS);
    return spare;
}

/* 動いている関数の数から外す。物はこの後で放されることがある。 */
void WINAPI DisassociateCurrentThreadFromCallback(Instance *instance) {
    DWORD before = GetLastError();
    if (!instance || instance->apart) {
        refuse();
        return;
    }
    lock_pool();
    instance->apart = TRUE;
    instance->object->running--;
    settle_object(instance->object);
    unlock_pool();
    SetLastError(before);
}

void WINAPI SetEventWhenCallbackReturns(Instance *instance, HANDLE event) {
    promise(instance, instance ? &instance->event : 0, event);
}

void WINAPI ReleaseMutexWhenCallbackReturns(Instance *instance, HANDLE mutex) {
    promise(instance, instance ? &instance->mutex : 0, mutex);
}

void WINAPI ReleaseSemaphoreWhenCallbackReturns(Instance *instance, HANDLE semaphore, DWORD count) {
    if (promise(instance, instance ? &instance->semaphore : 0, semaphore)) {
        instance->count = count;
    }
}

void WINAPI LeaveCriticalSectionWhenCallbackReturns(Instance *instance, CRITICAL_SECTION *section) {
    promise(instance, instance ? (HANDLE *)&instance->section : 0, (HANDLE)section);
}

void WINAPI FreeLibraryWhenCallbackReturns(Instance *instance, HANDLE library) {
    promise(instance, instance ? &instance->library : 0, library);
}

/* ---- 読み書き ---- */

/* 全ての読み書きの知らせを受けるポートと、それを読むスレッド。初めて結ぶときに作る。 */
static HANDLE io_port;
static Object *bound_objects;

/* 知らせを一つ物へ渡す。錠を持って呼ぶ。 */
static void deliver(Object *object, IOSTATUS *overlapped, DWORD error, DWORD bytes) {
    Answer *answer;
    if (object->kind == IO) {
        if (object->discard) {
            object->discard--;
            settle_object(object);
            return;
        }
        if (!object->expected) {
            CrtUnsupported("StartThreadpoolIo", "知らせていない読み書きの完了");
        }
        object->expected--;
    } else if (!object->function.bound) {
        CrtUnsupported("BindIoCompletionCallback", "NULL の関数に届いた完了");
    }
    answer = (Answer *)take_memory(sizeof(Answer));
    if (!answer) {
        CrtUnsupported("CreateThreadpoolIo", "完了を覚える記憶が取れない");
    }
    /* CreateThreadpoolIo の関数は Win32 のエラーを、BindIoCompletionCallback の関数は NTSTATUS を受ける (guest/tpio.golden)。 */
    answer->result = object->kind == IO ? error : overlapped->internal;
    answer->bytes = bytes;
    answer->overlapped = overlapped;
    answer_with(object, answer);
}

static DWORD WINAPI dispatch(LPVOID unused) {
    (void)unused;
    for (;;) {
        DWORD bytes = 0;
        DWORD key = 0;
        IOSTATUS *overlapped = 0;
        DWORD error = GetQueuedCompletionStatus(io_port, &bytes, &key, &overlapped, INFINITE) ? 0 : GetLastError();
        if (!overlapped) {
            CrtUnsupported("CreateThreadpoolIo", "知らせの無い失敗");
        }
        lock_pool();
        deliver((Object *)key, overlapped, error, bytes);
        unlock_pool();
    }
}

/* ファイル `file` の知らせを `object` へ結ぶ。錠を持って呼ぶ。結べなければ最後のエラーが理由を持つ。 */
static BOOL associate(HANDLE file, Object *object) {
    if (file == INVALID_HANDLE_VALUE) {
        /* この値は CreateIoCompletionPort では新しいポートを意味する。 */
        SetLastError(ERROR_INVALID_HANDLE);
        return FALSE;
    }
    if (!io_port) {
        HANDLE thread;
        io_port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, 0, 0, 0);
        thread = io_port ? CreateThread(0, 0, dispatch, 0, 0, 0) : 0;
        if (!thread) {
            CrtUnsupported("CreateThreadpoolIo", "完了を受けるポートかスレッドが作れない");
        }
        CloseHandle(thread);
    }
    return CreateIoCompletionPort(file, io_port, (DWORD)object, 0) != 0;
}

Object *WINAPI CreateThreadpoolIo(HANDLE file, IO_CALLBACK function, LPVOID context, const ENVIRON *environ) {
    DWORD before = GetLastError();
    Object *io;
    if (!given(file)) {
        return 0;
    }
    io = new_object(IO, (const void *)function, context, environ);
    if (!io) {
        return 0;
    }
    if (!associate(file, io)) {
        DWORD refused = GetLastError();
        io->finalize = 0;
        release(io, FALSE, 0);
        unlock_pool();
        SetLastError(refused);
        return 0;
    }
    unlock_pool();
    SetLastError(before);
    return io;
}

void WINAPI StartThreadpoolIo(Object *io) {
    DWORD before = GetLastError();
    if (!given(io)) {
        return;
    }
    lock_pool();
    if (io->discard) {
        CrtUnsupported("StartThreadpoolIo", "取り消した読み書きが済む前の次の読み書き");
    }
    io->expected++;
    unlock_pool();
    SetLastError(before);
}

void WINAPI CancelThreadpoolIo(Object *io) {
    DWORD before = GetLastError();
    if (!given(io)) {
        return;
    }
    lock_pool();
    if (!io->expected) {
        CrtUnsupported("CancelThreadpoolIo", "知らせていない読み書きの取り消し");
    }
    io->expected--;
    settle_object(io);
    unlock_pool();
    SetLastError(before);
}

void WINAPI WaitForThreadpoolIoCallbacks(Object *io, BOOL cancel) {
    if (given(io)) {
        wait_quiet(io, cancel);
    }
}

void WINAPI CloseThreadpoolIo(Object *io) {
    if (!given(io)) {
        return;
    }
    if (io->expected) {
        CrtUnsupported("CloseThreadpoolIo", "済んでいない読み書きのある物");
    }
    close_object(io);
}

/* 関数ごとの物。同じ関数で結んだファイルは一つの物を使うので、ファイルを閉じても覚えは増えない。錠を持って呼ぶ。 */
static Object *bound_for(COMPLETION function) {
    Object *object = bound_objects;
    while (object && object->function.bound != function) {
        object = object->next_bound;
    }
    if (!object) {
        object = (Object *)take_memory(sizeof(Object));
        if (!object || !staffed(&common_lane)) {
            CrtUnsupported("BindIoCompletionCallback", "関数を呼ぶ記憶かスレッドが取れない");
        }
        common_lane.users++;
        object->kind = BOUND;
        object->function.bound = function;
        object->lane = &common_lane;
        object->job.run = run_object;
        object->job.owner = object;
        object->job.priority = ORDINARY;
        object->next_bound = bound_objects;
        bound_objects = object;
    }
    return object;
}

BOOL WINAPI BindIoCompletionCallback(HANDLE file, COMPLETION function, DWORD flags) {
    DWORD before = GetLastError();
    BOOL bound;
    if (flags || !file) {
        SetLastError(ERROR_INVALID_PARAMETER);
        return FALSE;
    }
    lock_pool();
    bound = associate(file, bound_for(function));
    unlock_pool();
    if (bound) {
        SetLastError(before);
    }
    return bound;
}
