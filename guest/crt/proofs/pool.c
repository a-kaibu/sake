/*
 * guest/crt/pool.c の関数の証明 (CBMC。scripts/ci/kani.py が動かし、docs/proofs.tsv が展開の上限と範囲を持つ)。ビルドする
 * DLL と同じ本体を取り込み、kernel32 の関数と kernelbase.c の関数だけをここで置く。眠る関数は、眠る間に他のスレッドがする
 * こと (仕事を終える・待つスレッドが一回りする) を代わりにする。
 */
#define SAKE_PROOF 1
#include "../pool.c"

DWORD nondet_dword(void);
BOOL nondet_bool(void);
MILLIS nondet_millis(void);

static DWORD error_word;
static DWORD ticks;
static DWORD locked;
static HANDLE signalled;
static DWORD threads_started;
static DWORD allocated;
static DWORD released;
static BOOL scarce;
/* 眠る間に仕事を終える登録と、一回りする待つスレッド。 */
static Entry *busy;
static Waiter *turning;

DWORD WINAPI GetLastError(void) {
    return error_word;
}

void WINAPI SetLastError(DWORD code) {
    error_word = code;
}

DWORD WINAPI timeGetTime(void) {
    return ticks;
}

void WINAPI AcquireSRWLockExclusive(volatile DWORD *lock) {
    __CPROVER_assert(lock == &pool && locked == 0, "錠を二重に取らない");
    locked = 1;
}

void WINAPI ReleaseSRWLockExclusive(volatile DWORD *lock) {
    __CPROVER_assert(lock == &pool && locked == 1, "取った錠だけを手放す");
    locked = 0;
}

BOOL WINAPI SleepConditionVariableSRW(volatile DWORD *variable, volatile DWORD *lock, DWORD milliseconds, DWORD flags) {
    (void)milliseconds;
    __CPROVER_assert(lock == &pool && locked == 1 && flags == 0, "錠を持って眠る");
    if (variable == &waiters_turned) {
        turning->turn++;
    }
    if (variable == &entries_gone) {
        busy->outstanding--;
        settle(busy);
    }
    error_word = nondet_dword();
    return TRUE;
}

void WINAPI WakeConditionVariable(volatile DWORD *variable) {
    (void)variable;
}

void WINAPI WakeAllConditionVariable(volatile DWORD *variable) {
    (void)variable;
}

/* 新しいスレッドは、呼んだ関数が錠を手放すまで進まない。 */
HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, THREAD_START start, LPVOID parameter, DWORD flags, DWORD *id) {
    (void)parameter;
    __CPROVER_assert(!security && !stack && !flags && !id, "既定の大きさで、すぐに動くスレッド");
    __CPROVER_assert(start == works || start == watches || start == waits, "置き場の三つの関数だけを始める");
    if (scarce && nondet_bool()) {
        error_word = nondet_dword();
        return 0;
    }
    threads_started++;
    return (HANDLE)4u;
}

HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name) {
    __CPROVER_assert(!security && !manual && !initial && !name, "起こすイベントは自動で戻り、合図なしで始まる");
    return scarce && nondet_bool() ? 0 : (HANDLE)8u;
}

BOOL WINAPI SetEvent(HANDLE event) {
    signalled = event;
    return TRUE;
}

BOOL WINAPI CloseHandle(HANDLE handle) {
    __CPROVER_assert(handle != 0, "取れたハンドルだけを閉じる");
    return TRUE;
}

DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *objects, BOOL all, DWORD milliseconds) {
    (void)count;
    (void)objects;
    (void)all;
    (void)milliseconds;
    return nondet_dword();
}

void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    __CPROVER_assume(0);
}

HANDLE WINAPI GetProcessHeap(void) {
    return (HANDLE)12u;
}

/* 塊は、型ごとに一つの 0 の置き場から渡す (どの証明も、同じ型の塊を二つは取らない)。 */
static Entry entry_block;
static Queue queue_block;
static Waiter waiter_block;
static Job job_block;

LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size) {
    static DWORD taken;
    DWORD kind = size == sizeof(Entry) ? 1u : size == sizeof(Queue) ? 2u : size == sizeof(Waiter) ? 4u : 8u;
    __CPROVER_assert(heap == (HANDLE)12u && flags == HEAP_ZERO_MEMORY && (kind != 8u || size == sizeof(Job)), "0 で埋めた塊を取る");
    if (scarce && nondet_bool()) {
        error_word = nondet_dword();
        return 0;
    }
    __CPROVER_assert(!(taken & kind), "同じ型の塊は一つ");
    taken |= kind;
    allocated++;
    switch (kind) {
    case 1u:
        return &entry_block;
    case 2u:
        return &queue_block;
    case 4u:
        return &waiter_block;
    default:
        return &job_block;
    }
}

BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block) {
    __CPROVER_assert(heap == (HANDLE)12u && flags == 0 && block != 0, "取った塊を放す");
    released++;
    return TRUE;
}

static void WINAPI callback(LPVOID parameter, BOOL timed_out) {
    (void)parameter;
    (void)timed_out;
}

static DWORD WINAPI job_function(LPVOID parameter) {
    (void)parameter;
    return 0;
}

/* 呼ぶ前の、任意の最後のエラーと時刻。 */
static DWORD begin(void) {
    error_word = nondet_dword();
    ticks = nondet_dword();
    clock_now = nondet_millis();
    __CPROVER_assume(clock_now < (1ull << 62));
    return error_word;
}

/* cbmc::proof */
void pool_clock(void) {
    MILLIS before = nondet_millis();
    DWORD later = nondet_dword();
    MILLIS at = nondet_millis();
    MILLIS due = nondet_millis();
    DWORD period = nondet_dword();
    MILLIS made;
    __CPROVER_assume(before < (1ull << 62) && at < (1ull << 62) && due < (1ull << 62) && period != 0);
    made = extended(before, later);
    __CPROVER_assert((DWORD)made == later && made >= before && made - before <= 0xFFFFFFFFull, "時計の折り返しを越えて進み、下の 32 ビットは時計と同じ");
    __CPROVER_assert((span(at, due) == 0) == (due <= at), "過ぎた期限だけが 0");
    __CPROVER_assert(span(at, due) != INFINITE && (due <= at || at + span(at, due) <= due), "期限を越えて眠らない");
    made = next_due(due, period, at);
    __CPROVER_assert(made > at && (due + period <= at || made == due + period), "次の期限は先で、遅れていなければ間隔どおり");
}

/* cbmc::proof */
void pool_timer_order(void) {
    static Entry entries[3];
    MILLIS due[3];
    DWORD i;
    DWORD removed = nondet_dword();
    Entry *seen;
    __CPROVER_assume(removed < 3u);
    for (i = 0; i < 3u; i++) {
        due[i] = nondet_millis();
        arm(&entries[i], due[i]);
    }
    disarm(&entries[removed]);
    __CPROVER_assert(!entries[removed].armed, "外したタイマーは待たない");
    seen = timers;
    __CPROVER_assert(seen && seen->later && !seen->later->later, "残りの二つだけが並ぶ");
    __CPROVER_assert(seen != &entries[removed] && seen->later != &entries[removed], "外したタイマーは列に無い");
    __CPROVER_assert(seen->due < seen->later->due || (seen->due == seen->later->due && seen < seen->later), "期限の順で、同じなら先に待った順");
}

/* cbmc::proof */
void pool_queue_work(void) {
    DWORD before = begin();
    DWORD flags = nondet_dword();
    LPVOID parameter = (LPVOID)nondet_dword();
    BOOL made;
    scarce = TRUE;
    made = QueueUserWorkItem(job_function, parameter, flags);
    __CPROVER_assert(!locked, "錠を手放して戻る");
    if (made) {
        __CPROVER_assert(error_word == before, "成功なら最後のエラーを変えない");
        __CPROVER_assert(common.queued == 1u && common.first == common.last && common.threads >= 1u && watching, "仕事が一つ並び、動かすスレッドがある");
        __CPROVER_assert(common.first->work == job_function && common.first->parameter == parameter && !common.first->owner, "頼まれた関数と引数");
    } else {
        __CPROVER_assert(error_word == ERROR_NOT_ENOUGH_MEMORY && common.queued == 0 && released == allocated, "失敗なら何も残さない");
    }
}

/* cbmc::proof */
void pool_timer_life(void) {
    DWORD before = begin();
    DWORD due = nondet_dword();
    DWORD period = nondet_dword();
    DWORD flags = nondet_dword();
    HANDLE completion = (HANDLE)nondet_dword();
    HANDLE timer = (HANDLE)5u;
    BOOL running = nondet_bool() ? TRUE : FALSE;
    Entry *entry;
    BOOL answer;
    scarce = TRUE;
    if (!CreateTimerQueueTimer(&timer, 0, callback, 0, due, period, flags)) {
        __CPROVER_assert(error_word == ERROR_NOT_ENOUGH_MEMORY && !timers && !default_queue.entries && released == allocated, "失敗なら何も残さない");
        return;
    }
    entry = (Entry *)timer;
    __CPROVER_assert(error_word == before && default_queue.entries == entry && entry->armed == (due != INFINITE), "INFINITE の他は期限を待つ");
    __CPROVER_assert(!entry->armed || (timers == entry && entry->due == clock_now + due), "期限は今から due の後");
    due = nondet_dword();
    entry->spent = nondet_bool() ? TRUE : FALSE;
    if (entry->spent) {
        disarm(entry);
    }
    __CPROVER_assert(ChangeTimerQueueTimer(0, timer, due, period) && error_word == before, "動いた後のタイマーも変える答えは TRUE");
    __CPROVER_assert(entry->armed == (!entry->spent && due != INFINITE), "動いた一度きりのタイマーは動かない");
    __CPROVER_assert(!ChangeTimerQueueTimer(0, 0, due, period) && error_word == ERROR_INVALID_PARAMETER, "NULL は変えられない");
    __CPROVER_assert(!DeleteTimerQueueTimer(0, 0, completion) && error_word == ERROR_INVALID_PARAMETER, "NULL は消せない");
    error_word = before;
    entry->outstanding = running ? 1u : 0u;
    busy = entry;
    signalled = 0;
    answer = DeleteTimerQueueTimer(0, timer, completion);
    __CPROVER_assert(!timers && !locked, "消したタイマーは期限を待たない");
    if (completion == INVALID_HANDLE_VALUE || !running) {
        __CPROVER_assert(answer && error_word == before && !default_queue.entries, "動いていないか、終わりまで待てば消し終えて TRUE");
        __CPROVER_assert(signalled == (completion == INVALID_HANDLE_VALUE ? 0 : completion), "消し終えたら合図する");
    } else {
        __CPROVER_assert(!answer && error_word == ERROR_IO_PENDING && signalled == 0, "動いていれば ERROR_IO_PENDING");
        entry->outstanding--;
        settle(entry);
        __CPROVER_assert(signalled == completion && !default_queue.entries, "動いている関数の終わりに合図する");
    }
}

/* cbmc::proof */
void pool_queue_delete(void) {
    DWORD before = begin();
    HANDLE completion = (HANDLE)nondet_dword();
    BOOL running = nondet_bool() ? TRUE : FALSE;
    BOOL old = nondet_bool() ? TRUE : FALSE;
    HANDLE timer;
    HANDLE queue;
    BOOL answer;
    queue = CreateTimerQueue();
    __CPROVER_assert(queue && error_word == before, "列を作っても最後のエラーを変えない");
    __CPROVER_assume(CreateTimerQueueTimer(&timer, queue, callback, 0, 1u, 0, 0));
    __CPROVER_assert(!DeleteTimerQueueEx(0, completion) && error_word == ERROR_INVALID_HANDLE, "NULL の列は ERROR_INVALID_HANDLE");
    error_word = before;
    busy = (Entry *)timer;
    busy->outstanding = running ? 1u : 0u;
    signalled = 0;
    if (old) {
        completion = 0;
    }
    answer = old ? DeleteTimerQueue(queue) : DeleteTimerQueueEx(queue, completion);
    __CPROVER_assert(!timers && !locked, "列のタイマーは期限を待たない");
    if (completion == INVALID_HANDLE_VALUE || !running) {
        __CPROVER_assert(answer && error_word == before && released == 2u, "動いていないか、終わりまで待てば全て放して TRUE");
    } else {
        __CPROVER_assert(!answer && error_word == ERROR_IO_PENDING && signalled == 0 && released == 0, "動いていれば ERROR_IO_PENDING");
        busy->outstanding--;
        settle(busy);
        __CPROVER_assert(released == 2u, "動いている関数の終わりに全て放す");
    }
    __CPROVER_assert(signalled == (completion == INVALID_HANDLE_VALUE ? 0 : completion), "消し終えたら合図する");
}

/* cbmc::proof */
void pool_wait_life(void) {
    DWORD before = begin();
    HANDLE object = (HANDLE)nondet_dword();
    HANDLE completion = (HANDLE)nondet_dword();
    DWORD milliseconds = nondet_dword();
    DWORD flags = nondet_dword();
    BOOL running = nondet_bool() ? TRUE : FALSE;
    BOOL old = nondet_bool() ? TRUE : FALSE;
    HANDLE wait = (HANDLE)5u;
    Entry *entry;
    BOOL answer;
    scarce = TRUE;
    if (!RegisterWaitForSingleObject(&wait, object, callback, 0, milliseconds, flags)) {
        __CPROVER_assert(!wait && released == allocated && error_word == (object ? ERROR_NOT_ENOUGH_MEMORY : ERROR_INVALID_PARAMETER), "失敗なら NULL を書き、何も残さない");
        return;
    }
    entry = (Entry *)wait;
    turning = entry->waiter;
    __CPROVER_assert(object && error_word == before && turning->count == 1u && turning->entries[0] == entry, "待つスレッドが受け持つ");
    __CPROVER_assert(signalled == turning->wake && entry->armed && entry->object == object, "待つスレッドを起こして待たせる");
    __CPROVER_assert(!UnregisterWaitEx(0, completion) && error_word == ERROR_INVALID_HANDLE, "NULL は外せない");
    error_word = before;
    entry->outstanding = running ? 1u : 0u;
    busy = entry;
    if (old) {
        completion = 0;
    }
    __CPROVER_assume(completion != turning->wake);
    answer = old ? UnregisterWait(wait) : UnregisterWaitEx(wait, completion);
    __CPROVER_assert(entry->spent && !locked, "外した印を待つスレッドが見る");
    if (completion == INVALID_HANDLE_VALUE || !running) {
        __CPROVER_assert(answer && error_word == before && released == 1u, "動いていないか、終わりまで待てば外し終えて TRUE");
        __CPROVER_assert(completion == 0 || completion == INVALID_HANDLE_VALUE || signalled == completion, "外し終えたら合図する");
    } else {
        __CPROVER_assert(!answer && error_word == ERROR_IO_PENDING && released == 0, "動いていれば ERROR_IO_PENDING");
    }
}
