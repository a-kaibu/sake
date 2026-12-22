/*
 * 細い読み書きの錠 (SRWLOCK)・条件変数・一度だけの初期化 (INIT_ONCE) の縦断シナリオ (kernel32 の AcquireSRWLock*・
 * TryAcquireSRWLock*・ReleaseSRWLock*・SleepConditionVariable*・InitOnce*)。
 *
 * 待つスレッドがある間の語はスタックの番地 (実行ごとに違う) なので、待つスレッドの無いときの語だけを書く。
 * 待ちの確かめ方は critsec.c と同じ: 持つ間は 100 ミリ秒の間に終わらず、抜けると終わる。
 * 起こされる順を書く所は、待つスレッドを 60 ミリ秒ずつ空けて並べる。
 */
#include "sehseen.h"

typedef DWORD(WINAPI *ONCE)(DWORD *once, LPVOID parameter, LPVOID *context);

IMPORT void WINAPI InitializeSRWLock(DWORD *lock);
IMPORT void WINAPI AcquireSRWLockExclusive(DWORD *lock);
IMPORT void WINAPI AcquireSRWLockShared(DWORD *lock);
IMPORT void WINAPI ReleaseSRWLockExclusive(DWORD *lock);
IMPORT void WINAPI ReleaseSRWLockShared(DWORD *lock);
IMPORT unsigned char WINAPI TryAcquireSRWLockExclusive(DWORD *lock);
IMPORT unsigned char WINAPI TryAcquireSRWLockShared(DWORD *lock);
IMPORT void WINAPI InitializeConditionVariable(DWORD *variable);
IMPORT void WINAPI WakeConditionVariable(DWORD *variable);
IMPORT void WINAPI WakeAllConditionVariable(DWORD *variable);
IMPORT BOOL WINAPI SleepConditionVariableCS(DWORD *variable, LPVOID section, DWORD milliseconds);
IMPORT BOOL WINAPI SleepConditionVariableSRW(DWORD *variable, DWORD *lock, DWORD milliseconds, DWORD flags);
IMPORT void WINAPI InitOnceInitialize(DWORD *once);
IMPORT BOOL WINAPI InitOnceExecuteOnce(DWORD *once, ONCE function, LPVOID parameter, LPVOID *context);
IMPORT BOOL WINAPI InitOnceBeginInitialize(DWORD *once, DWORD flags, BOOL *pending, LPVOID *context);
IMPORT BOOL WINAPI InitOnceComplete(DWORD *once, DWORD flags, LPVOID context);
IMPORT void WINAPI InitializeCriticalSection(DWORD *section);
IMPORT void WINAPI EnterCriticalSection(DWORD *section);
IMPORT void WINAPI LeaveCriticalSection(DWORD *section);
IMPORT BOOL WINAPI TryEnterCriticalSection(DWORD *section);
IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 0x1234u
#define GAP 60u
#define SHORT 100u

static DWORD lock;
static DWORD variable;
static DWORD section[6];
static DWORD once;

/* 名前、語、最後のエラーを書く。 */
static void word(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(" word=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* 語は呼び出しの後に読む (引数の評価の順によらない)。 */
static void answer_word(const char *name, DWORD got, const DWORD *value) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex(got);
    put(" word=");
    put_hex(*value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* 例外を見て抜け出す。 */
static DWORD raised_code;
static DWORD raised_flags;
static DWORD raised_params;

static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    raised_code = record->code;
    raised_flags = record->flags;
    raised_params = record->params;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void raised(const char *name, void (*body)(void), DWORD *value) {
    Registration frame;
    DWORD escaped;
    raised_code = 0;
    raised_flags = 0;
    raised_params = 0;
    escaped = attempt(&frame, on_raise, body);
    put(name);
    put(" escaped=");
    put_hex(escaped);
    put(" code=");
    put_hex(raised_code);
    put(" flags=");
    put_hex(raised_flags);
    put(" params=");
    put_hex(raised_params);
    put(" word=");
    put_hex(*value);
    put("\r\n");
    SetLastError(MARK);
}

static void release_exclusive(void) {
    ReleaseSRWLockExclusive(&lock);
}

static void release_shared(void) {
    ReleaseSRWLockShared(&lock);
}

static void one_thread(void) {
    lock = 0xCCCCCCCCu;
    InitializeSRWLock(&lock);
    word("srw.init", lock);
    AcquireSRWLockExclusive(&lock);
    word("srw.exclusive", lock);
    answer_word("srw.exclusive.try_exclusive", TryAcquireSRWLockExclusive(&lock), &lock);
    answer_word("srw.exclusive.try_shared", TryAcquireSRWLockShared(&lock), &lock);
    ReleaseSRWLockExclusive(&lock);
    word("srw.exclusive.released", lock);
    AcquireSRWLockShared(&lock);
    word("srw.shared", lock);
    AcquireSRWLockShared(&lock);
    word("srw.shared.twice", lock);
    answer_word("srw.shared.try_shared", TryAcquireSRWLockShared(&lock), &lock);
    answer_word("srw.shared.try_exclusive", TryAcquireSRWLockExclusive(&lock), &lock);
    ReleaseSRWLockShared(&lock);
    word("srw.shared.released1", lock);
    ReleaseSRWLockShared(&lock);
    word("srw.shared.released2", lock);
    ReleaseSRWLockShared(&lock);
    word("srw.shared.released3", lock);
    answer_word("srw.free.try_exclusive", TryAcquireSRWLockExclusive(&lock), &lock);
    ReleaseSRWLockExclusive(&lock);
    answer_word("srw.free.try_shared", TryAcquireSRWLockShared(&lock), &lock);
    ReleaseSRWLockShared(&lock);
    lock = 0;
    raised("srw.free.release_exclusive", release_exclusive, &lock);
    lock = 0;
    raised("srw.free.release_shared", release_shared, &lock);
    /* 排他で取った錠を共有として抜ける、共有で取った錠を排他として抜ける。 */
    lock = 0;
    AcquireSRWLockExclusive(&lock);
    raised("srw.exclusive.release_shared", release_shared, &lock);
    lock = 0;
    AcquireSRWLockShared(&lock);
    raised("srw.shared.release_exclusive", release_exclusive, &lock);
    lock = 0;
    AcquireSRWLockShared(&lock);
    AcquireSRWLockShared(&lock);
    raised("srw.shared.twice.release_exclusive", release_exclusive, &lock);
    lock = 0;
}

/* 入った順に名前を並べる。 */
static volatile LONG entered;
static volatile DWORD order[8];

static void enter_order(DWORD name) {
    LONG at = InterlockedIncrement(&entered);
    order[at - 1] = name;
}

static void show_order(const char *name) {
    LONG i;
    put(name);
    put(" order=");
    for (i = 0; i < entered; i++) {
        char text[2] = {(char)order[i], 0};
        put(text);
    }
    put("\r\n");
    entered = 0;
}

static DWORD WINAPI exclusive(LPVOID name) {
    AcquireSRWLockExclusive(&lock);
    enter_order((DWORD)name);
    Sleep(20);
    ReleaseSRWLockExclusive(&lock);
    return 1;
}

static DWORD WINAPI shared(LPVOID name) {
    AcquireSRWLockShared(&lock);
    enter_order((DWORD)name);
    Sleep(20);
    ReleaseSRWLockShared(&lock);
    return 2;
}

static DWORD tried_shared;
static DWORD tried_exclusive;

static DWORD WINAPI try_both(LPVOID parameter) {
    (void)parameter;
    tried_shared = TryAcquireSRWLockShared(&lock);
    if (tried_shared) {
        ReleaseSRWLockShared(&lock);
    }
    tried_exclusive = TryAcquireSRWLockExclusive(&lock);
    if (tried_exclusive) {
        ReleaseSRWLockExclusive(&lock);
    }
    return 3;
}

static HANDLE start(THREAD_START body, char name) {
    return CreateThread(NULL, 0, body, (LPVOID)(DWORD)name, 0, NULL);
}

static void finish(const char *name, HANDLE thread) {
    DWORD code = 0;
    DWORD waited = WaitForSingleObject(thread, 5000);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    put(name);
    put(" waited=");
    put_hex(waited);
    put(" code=");
    put_hex(code);
    put("\r\n");
}

static void contended(void) {
    HANDLE a, b, c;
    lock = 0;
    AcquireSRWLockExclusive(&lock);
    a = start(exclusive, 'a');
    line("srw.held.exclusive.blocked", WaitForSingleObject(a, SHORT));
    finish("srw.held.try", start(try_both, 't'));
    line("srw.held.try_shared", tried_shared);
    line("srw.held.try_exclusive", tried_exclusive);
    ReleaseSRWLockExclusive(&lock);
    finish("srw.held.exclusive", a);
    SetLastError(MARK);
    word("srw.held.after", lock);
    entered = 0;

    /* 共有で持つ間、共有はすぐ入り、排他は待つ。排他が待つ間の新しい共有。 */
    AcquireSRWLockShared(&lock);
    finish("srw.shared.shared", start(shared, 's'));
    a = start(exclusive, 'x');
    line("srw.shared.exclusive.blocked", WaitForSingleObject(a, SHORT));
    finish("srw.queued.try", start(try_both, 't'));
    line("srw.queued.try_shared", tried_shared);
    line("srw.queued.try_exclusive", tried_exclusive);
    b = start(shared, 'y');
    line("srw.queued.shared.blocked", WaitForSingleObject(b, SHORT));
    ReleaseSRWLockShared(&lock);
    finish("srw.queued.exclusive", a);
    finish("srw.queued.shared", b);
    show_order("srw.queued");
    SetLastError(MARK);
    word("srw.queued.after", lock);

    /* 排他で持つ間に、排他・排他・排他の順に並んだスレッドの入る順。 */
    AcquireSRWLockExclusive(&lock);
    a = start(exclusive, 'a');
    Sleep(GAP);
    b = start(exclusive, 'b');
    Sleep(GAP);
    c = start(exclusive, 'c');
    Sleep(GAP);
    ReleaseSRWLockExclusive(&lock);
    finish("srw.line.a", a);
    finish("srw.line.b", b);
    finish("srw.line.c", c);
    show_order("srw.line");
    SetLastError(MARK);
    word("srw.line.after", lock);
}

/* 条件変数で待つスレッド。 */
static volatile DWORD use_section;
static volatile DWORD sleep_flags;
static volatile DWORD sleep_error;

static DWORD WINAPI sleeper(LPVOID name) {
    DWORD got;
    if (use_section) {
        EnterCriticalSection(section);
    } else if (sleep_flags) {
        AcquireSRWLockShared(&lock);
    } else {
        AcquireSRWLockExclusive(&lock);
    }
    SetLastError(MARK);
    if (use_section) {
        got = (DWORD)SleepConditionVariableCS(&variable, section, INFINITE);
    } else {
        got = (DWORD)SleepConditionVariableSRW(&variable, &lock, INFINITE, sleep_flags);
    }
    sleep_error = GetLastError();
    enter_order((DWORD)name);
    if (use_section) {
        LeaveCriticalSection(section);
    } else if (sleep_flags) {
        ReleaseSRWLockShared(&lock);
    } else {
        ReleaseSRWLockExclusive(&lock);
    }
    return got;
}

static void sleepers(const char *name) {
    HANDLE a, b, c;
    put(name);
    put(":\r\n");
    variable = 0;
    a = start(sleeper, 'a');
    Sleep(GAP);
    b = start(sleeper, 'b');
    Sleep(GAP);
    c = start(sleeper, 'c');
    Sleep(GAP);
    /* 眠る間は錠を手放している。 */
    if (use_section) {
        line("cv.section.free", (DWORD)TryEnterCriticalSection(section));
        LeaveCriticalSection(section);
    } else {
        line("cv.lock.word", lock);
    }
    line("cv.asleep", WaitForSingleObject(a, 0));
    WakeConditionVariable(&variable);
    Sleep(GAP);
    show_order("cv.wake.first");
    WakeAllConditionVariable(&variable);
    finish("cv.a", a);
    finish("cv.b", b);
    finish("cv.c", c);
    line("cv.rest", (DWORD)entered);
    entered = 0;
    line("cv.error", sleep_error);
    SetLastError(MARK);
    word("cv.after", variable);
}

static void conditions(void) {
    InitializeCriticalSection(section);
    variable = 0;
    SetLastError(MARK);
    EnterCriticalSection(section);
    answer_word("cv.cs.timeout0", (DWORD)SleepConditionVariableCS(&variable, section, 0), &variable);
    answer_word("cv.cs.timeout30", (DWORD)SleepConditionVariableCS(&variable, section, 30), &variable);
    line("cv.cs.lock_count", section[1]);
    line("cv.cs.recursion", section[2]);
    EnterCriticalSection(section);
    SetLastError(MARK);
    answer_word("cv.cs.recursive.timeout30", (DWORD)SleepConditionVariableCS(&variable, section, 30), &variable);
    line("cv.cs.recursive.recursion", section[2]);
    LeaveCriticalSection(section);
    LeaveCriticalSection(section);
    lock = 0;
    SetLastError(MARK);
    AcquireSRWLockExclusive(&lock);
    answer_word("cv.srw.timeout0", (DWORD)SleepConditionVariableSRW(&variable, &lock, 0, 0), &variable);
    word("cv.srw.timeout0.lock", lock);
    answer_word("cv.srw.timeout30", (DWORD)SleepConditionVariableSRW(&variable, &lock, 30, 0), &variable);
    word("cv.srw.timeout30.lock", lock);
    answer_word("cv.srw.flags2", (DWORD)SleepConditionVariableSRW(&variable, &lock, 30, 2), &variable);
    word("cv.srw.flags2.lock", lock);
    answer_word("cv.srw.flags3", (DWORD)SleepConditionVariableSRW(&variable, &lock, 30, 3), &variable);
    word("cv.srw.flags3.lock", lock);
    lock = 0;
    AcquireSRWLockShared(&lock);
    answer_word("cv.srw.shared.timeout30", (DWORD)SleepConditionVariableSRW(&variable, &lock, 30, 1), &variable);
    word("cv.srw.shared.lock", lock);
    ReleaseSRWLockShared(&lock);
    use_section = 1;
    sleepers("cv.cs");
    use_section = 0;
    sleepers("cv.srw.exclusive");
    sleep_flags = 1;
    sleepers("cv.srw.shared");
}

/* 一度だけの初期化の関数。 */
static volatile LONG runs;
static DWORD give_context;
static DWORD give_result;
static DWORD give_delay;
static DWORD give_error;
static DWORD seen_word;
static DWORD seen_parameter;
static DWORD seen_context;

static DWORD WINAPI first(DWORD *which, LPVOID parameter, LPVOID *context) {
    DWORD result = give_result;
    InterlockedIncrement(&runs);
    seen_word = *which;
    seen_parameter = (DWORD)parameter;
    seen_context = context ? (DWORD)*context : 0xFFFFFFFFu;
    if (context) {
        *context = (LPVOID)give_context;
    }
    /* 二つ目に呼ばれたら成功する (失敗した初期化は、待っていたスレッドがやり直す)。 */
    give_result = 1;
    Sleep(give_delay);
    SetLastError(give_error);
    return result;
}

static LPVOID got_context;

static void execute(const char *name, DWORD result, DWORD context, DWORD null_context) {
    DWORD returned;
    give_result = result;
    give_context = context;
    give_error = 0x5678u;
    got_context = (LPVOID)0xAAAAAAAAu;
    runs = 0;
    SetLastError(MARK);
    returned = (DWORD)InitOnceExecuteOnce(&once, first, (LPVOID)0x77u, null_context ? NULL : &got_context);
    answer_word(name, returned, &once);
    line("  runs", (DWORD)runs);
    line("  context", (DWORD)got_context);
    if (runs) {
        line("  callback.parameter", seen_parameter);
        line("  callback.context", seen_context);
        line("  callback.word", seen_word);
    }
}

static void begin(const char *name, DWORD flags) {
    BOOL pending = 0x55;
    DWORD returned;
    got_context = (LPVOID)0xAAAAAAAAu;
    SetLastError(MARK);
    returned = (DWORD)InitOnceBeginInitialize(&once, flags, &pending, &got_context);
    answer_word(name, returned, &once);
    line("  pending", (DWORD)pending);
    line("  context", (DWORD)got_context);
}

static void complete(const char *name, DWORD flags, DWORD context) {
    DWORD returned;
    SetLastError(MARK);
    returned = (DWORD)InitOnceComplete(&once, flags, (LPVOID)context);
    answer_word(name, returned, &once);
}

static void bad_context(void) {
    execute("once.execute.context3", 1, 0x1003u, 0);
}

static DWORD WINAPI once_thread(LPVOID name) {
    LPVOID context = NULL;
    DWORD got = (DWORD)InitOnceExecuteOnce(&once, first, name, &context);
    return got == 1u ? (DWORD)context : 0xEEu;
}

static void once_threads(const char *name, DWORD result) {
    HANDLE a, b;
    once = 0;
    runs = 0;
    give_result = result;
    give_context = 0x40u;
    give_delay = 150;
    a = start(once_thread, 'a');
    Sleep(GAP);
    b = start(once_thread, 'b');
    put(name);
    put(":\r\n");
    line("  second.blocked", WaitForSingleObject(b, 30));
    finish("  a", a);
    finish("  b", b);
    line("  runs", (DWORD)runs);
    line("  word", once);
    give_delay = 0;
}

static void once_rules(void) {
    DWORD i;
    static const DWORD begins[] = {0u, 1u, 2u, 3u, 4u, 8u, 0x80000000u};
    once = 0xCCCCCCCCu;
    SetLastError(MARK);
    InitOnceInitialize(&once);
    word("once.init", once);
    execute("once.execute.failed", 0, 0x1000u, 0);
    execute("once.execute", 1, 0x1000u, 0);
    execute("once.execute.again", 1, 0x2000u, 0);
    execute("once.execute.again.null", 1, 0x2000u, 1);
    once = 0;
    execute("once.execute.null", 1, 0x1000u, 1);
    once = 0;
    execute("once.execute.result2", 2, 0x1000u, 0);
    once = 0;
    raised("once.execute.context3.raised", bad_context, &once);
    for (i = 0; i < sizeof(begins) / sizeof(begins[0]); i++) {
        line("once.begin.flags", begins[i]);
        once = 0;
        begin("once.begin.fresh", begins[i]);
        /* 終えた後。 */
        once = 0x1002u;
        begin("once.begin.done", begins[i]);
    }
    /* 同期の初期化を始めて終える。 */
    once = 0;
    begin("once.sync.begin", 0);
    begin("once.sync.check", 1);
    begin("once.sync.async", 2);
    complete("once.sync.complete", 0, 0x3000u);
    complete("once.sync.complete.again", 0, 0x4000u);
    begin("once.sync.after", 0);
    once = 0;
    begin("once.sync.begin2", 0);
    complete("once.sync.failed.context", 4, 0x3000u);
    complete("once.sync.failed", 4, 0);
    once = 0;
    begin("once.sync.begin3", 0);
    complete("once.sync.complete.async", 2, 0x3000u);
    complete("once.sync.complete.context1", 0, 0x3001u);
    complete("once.sync.complete.flags1", 1, 0x3000u);
    complete("once.sync.complete.flags6", 6, 0);
    complete("once.sync.complete.flags8", 8, 0);
    /* 始めていないものを終える。 */
    once = 0;
    complete("once.fresh.complete", 0, 0x3000u);
    complete("once.fresh.complete.async", 2, 0x3000u);
    complete("once.fresh.failed", 4, 0);
    /* 非同期の初期化。 */
    once = 0;
    begin("once.async.begin", 2);
    begin("once.async.begin.second", 2);
    begin("once.async.check", 1);
    begin("once.async.sync", 0);
    complete("once.async.complete.sync", 0, 0x5000u);
    complete("once.async.failed", 6, 0);
    complete("once.async.complete", 2, 0x5000u);
    complete("once.async.complete.second", 2, 0x6000u);
    begin("once.async.after", 2);
    once_threads("once.threads", 1);
    once_threads("once.threads.failed", 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("srwlock: start\r\n");
    SetLastError(MARK);
    one_thread();
    contended();
    conditions();
    once_rules();
    put("srwlock: end\r\n");
    ExitProcess(42);
}
