/*
 * guest/crt/pool.c の関数の証明 (CBMC。`sake-ci kani` が動かす)。ビルドする
 * DLL と同じ本体を取り込む。
 */
#include "lane.h"

#include "../pool.c"

/* 眠る間に関数を終える登録。 */
static Entry *busy;

static BOOL other_start(THREAD_START start) {
    (void)start;
    return FALSE;
}

static void others_finish(void) {
    busy->outstanding--;
    settle(busy);
}

/* 塊は、型ごとに一つの 0 の置き場から渡す (どの証明も、同じ型の塊を二つは取らない)。 */
static Entry entry_block;
static Queue queue_block;
static Watcher watcher_block;
static Call call_block;

LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size) {
    static DWORD taken;
    DWORD kind = size == sizeof(Entry) ? 1u : size == sizeof(Queue) ? 2u : size == sizeof(Watcher) ? 4u : 8u;
    __CPROVER_assert(heap == (HANDLE)12u && flags == HEAP_ZERO_MEMORY && (kind != 8u || size == sizeof(Call)), "0 で埋めた塊を取る");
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
        return &watcher_block;
    default:
        return &call_block;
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

/* 範囲: lane.c の時計の伸ばし方・眠る長さ・次の期限 (CBMC)。2^62 未満の全ての時刻と全ての時計・間隔。 */
/* cbmc::proof unwind(1) */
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

/* 範囲: lane.c の期限の列 (CBMC)。任意の期限の三つを並べて任意の一つを外した後の順。 */
/* cbmc::proof unwind(5) */
void pool_timer_order(void) {
    static Alarm entries[3];
    MILLIS due[3];
    DWORD i;
    DWORD removed = nondet_dword();
    Alarm *seen;
    __CPROVER_assume(removed < 3u);
    for (i = 0; i < 3u; i++) {
        due[i] = nondet_millis();
        arm(&entries[i], due[i]);
    }
    disarm(&entries[removed]);
    __CPROVER_assert(!entries[removed].armed, "外したタイマーは待たない");
    seen = alarms;
    __CPROVER_assert(seen && seen->later && !seen->later->later, "残りの二つだけが並ぶ");
    __CPROVER_assert(seen != &entries[removed] && seen->later != &entries[removed], "外したタイマーは列に無い");
    __CPROVER_assert(seen->due < seen->later->due || (seen->due == seen->later->due && seen < seen->later), "期限の順で、同じなら先に待った順");
}

/* 範囲: QueueUserWorkItem (CBMC)。任意のフラグ・引数・最後のエラー、記憶とスレッドが取れない全ての場合。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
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
        __CPROVER_assert(common_lane.queued == 1u && common_lane.first[ORDINARY] == common_lane.last[ORDINARY] && common_lane.threads >= 1u && watching, "仕事が一つ並び、動かすスレッドがある");
        __CPROVER_assert(((Call *)common_lane.first[ORDINARY])->work == job_function && ((Call *)common_lane.first[ORDINARY])->parameter == parameter, "頼まれた関数と引数");
    } else {
        __CPROVER_assert(error_word == ERROR_NOT_ENOUGH_MEMORY && common_lane.queued == 0 && released == allocated, "失敗なら何も残さない");
    }
}

/* 範囲: 既定の列のタイマー一つを作る・変える・消す (CBMC)。任意の期限・間隔・フラグ・completion、関数が動いているかの全ての場合。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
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
        __CPROVER_assert(error_word == ERROR_NOT_ENOUGH_MEMORY && !alarms && !default_queue.entries && released == allocated, "失敗なら何も残さない");
        return;
    }
    entry = (Entry *)timer;
    __CPROVER_assert(error_word == before && default_queue.entries == entry && entry->alarm.armed == (due != INFINITE), "INFINITE の他は期限を待つ");
    __CPROVER_assert(!entry->alarm.armed || (alarms == &entry->alarm && entry->alarm.due == clock_now + due), "期限は今から due の後");
    due = nondet_dword();
    entry->spent = nondet_bool() ? TRUE : FALSE;
    if (entry->spent) {
        disarm(&entry->alarm);
    }
    __CPROVER_assert(ChangeTimerQueueTimer(0, timer, due, period) && error_word == before, "動いた後のタイマーも変える答えは TRUE");
    __CPROVER_assert(entry->alarm.armed == (!entry->spent && due != INFINITE), "動いた一度きりのタイマーは動かない");
    __CPROVER_assert(!ChangeTimerQueueTimer(0, 0, due, period) && error_word == ERROR_INVALID_PARAMETER, "NULL は変えられない");
    __CPROVER_assert(!DeleteTimerQueueTimer(0, 0, completion) && error_word == ERROR_INVALID_PARAMETER, "NULL は消せない");
    error_word = before;
    entry->outstanding = running ? 1u : 0u;
    busy = entry;
    signalled = 0;
    answer = DeleteTimerQueueTimer(0, timer, completion);
    __CPROVER_assert(!alarms && !locked, "消したタイマーは期限を待たない");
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

/* 範囲: タイマー一つの列を消す (CBMC)。任意の completion と、関数が動いているかの全ての場合。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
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
    __CPROVER_assert(!alarms && !locked, "列のタイマーは期限を待たない");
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

/* 範囲: 待ちの登録一つを作って外す (CBMC)。任意の対象・時間・フラグ・completion、関数が動いているかの全ての場合。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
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
    Watcher *watcher;
    BOOL answer;
    scarce = TRUE;
    if (!RegisterWaitForSingleObject(&wait, object, callback, 0, milliseconds, flags)) {
        __CPROVER_assert(!wait && released == allocated && error_word == (object ? ERROR_NOT_ENOUGH_MEMORY : ERROR_INVALID_PARAMETER), "失敗なら NULL を書き、何も残さない");
        return;
    }
    entry = (Entry *)wait;
    departing = &entry->watch;
    watcher = entry->watch.watcher;
    __CPROVER_assert(object && error_word == before && watcher->count == 1u && watcher->watches[0] == &entry->watch, "待つスレッドが受け持つ");
    __CPROVER_assert(signalled == watcher->wake && !entry->watch.leaving && entry->watch.object == object, "待つスレッドを起こして待たせる");
    __CPROVER_assert(!UnregisterWaitEx(0, completion) && error_word == ERROR_INVALID_HANDLE, "NULL は外せない");
    error_word = before;
    entry->outstanding = running ? 1u : 0u;
    busy = entry;
    if (old) {
        completion = 0;
    }
    __CPROVER_assume(completion != watcher->wake);
    answer = old ? UnregisterWait(wait) : UnregisterWaitEx(wait, completion);
    __CPROVER_assert(entry->watch.leaving && !entry->watch.watcher && !locked, "外した印を待つスレッドが見る");
    if (completion == INVALID_HANDLE_VALUE || !running) {
        __CPROVER_assert(answer && error_word == before && released == 1u, "動いていないか、終わりまで待てば外し終えて TRUE");
        __CPROVER_assert(completion == 0 || completion == INVALID_HANDLE_VALUE || signalled == completion, "外し終えたら合図する");
    } else {
        __CPROVER_assert(!answer && error_word == ERROR_IO_PENDING && released == 0, "動いていれば ERROR_IO_PENDING");
    }
}
