/*
 * guest/crt/kernelbase.c の関数の証明 (CBMC。scripts/ci/kani.py が Kani に同梱の cbmc で一つずつ動かし、
 * docs/proofs.tsv が展開の上限と範囲を持つ)。ビルドする DLL と同じ本体を取り込み、スレッド環境 (TEB) と
 * 互換層の口 (SectionWait・SectionWake・TlsExpand・PeekMessageHost・CrtUnsupported) だけをここで置く。
 *
 * 証明の印: `/\* cbmc::proof *\/` の次の行が `void 名前(void) {`。
 */
#define SAKE_PROOF 1
#include "../kernelbase.c"

DWORD nondet_dword(void);
int nondet_int(void);

/* スレッド環境の 4 KiB (TLS の追加の欄の指し先 0xF94 まで)。 */
#define TEB_BYTES 0x1000u
static DWORD thread_env[TEB_BYTES / 4u];

static DWORD teb(DWORD offset) {
    __CPROVER_assert(offset % 4u == 0 && offset < TEB_BYTES, "スレッド環境の中の 4 バイトの欄だけを読む");
    return thread_env[offset / 4u];
}

static void set_teb(DWORD offset, DWORD value) {
    __CPROVER_assert(offset % 4u == 0 && offset < TEB_BYTES, "スレッド環境の中の 4 バイトの欄だけを書く");
    thread_env[offset / 4u] = value;
}

/* 互換層の口を呼んだ回数と引数。 */
static int unsupported_calls;
static int wait_calls;
static int wake_calls;
static int expand_calls;
static DWORD expand_index;
static LPVOID expand_value;
static BOOL expand_result;

void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    unsupported_calls++;
}

/*
 * 待つ間に、持っていた他のスレッドが抜けて一つを起こす (release_slowly と同じ書き換え: 持ち主のビットを戻し、
 * 起こしたスレッドが無い印を落とす)。待つスレッドは LockCount に数えてから呼ぶ。
 */
void WINAPI SectionWait(CRITICAL_SECTION *section) {
    DWORD old = (DWORD)section->lock_count;
    __CPROVER_assert(((~old) >> 2) != 0, "待つスレッドは自分を数えてから待つ");
    __CPROVER_assert(section->lock_semaphore == CONTENDED, "待ったセクションの LockSemaphore は -1");
    wait_calls++;
    section->owning_thread = 0;
    section->recursion_count = 0;
    section->lock_count = (LONG)((old | UNLOCKED) & ~(DWORD)NONE_WOKEN);
}

void WINAPI SectionWake(CRITICAL_SECTION *section) {
    (void)section;
    wake_calls++;
}

BOOL WINAPI TlsExpand(DWORD index, LPVOID value) {
    expand_calls++;
    expand_index = index;
    expand_value = value;
    return expand_result;
}

/* PeekMessageHost を呼んだ回数、引数、答え。 */
static int peek_calls;
static void *peek_msg;
static HWND peek_hwnd;
static UINT peek_first;
static UINT peek_last;
static UINT peek_flags;
static BOOL peek_result;

BOOL WINAPI PeekMessageHost(void *msg, HWND hwnd, UINT first, UINT last, UINT flags) {
    peek_calls++;
    peek_msg = msg;
    peek_hwnd = hwnd;
    peek_first = first;
    peek_last = last;
    peek_flags = flags;
    return peek_result;
}

/* 一貫した RTL_CRITICAL_SECTION: 持ち主が無ければ回数 0、あれば 0 でない持ち主と 1 以上の回数。待つ数は 2^20 未満。 */
static CRITICAL_SECTION consistent_section(void) {
    CRITICAL_SECTION section;
    DWORD lock_count = nondet_dword();
    section.debug_info = nondet_dword();
    section.lock_count = (LONG)lock_count;
    section.recursion_count = nondet_dword();
    section.owning_thread = nondet_dword();
    section.lock_semaphore = nondet_dword();
    section.spin_count = nondet_dword();
    __CPROVER_assume(((~lock_count) >> 2) < (1u << 20));
    if (lock_count & UNLOCKED) {
        __CPROVER_assume(section.owning_thread == 0 && section.recursion_count == 0);
    } else {
        __CPROVER_assume(section.owning_thread != 0 && section.recursion_count >= 1 && section.recursion_count < 0x7FFFFFFFu);
    }
    return section;
}

/* 呼んだスレッドの ID (0 でない)。 */
static DWORD caller(void) {
    DWORD me = nondet_dword();
    __CPROVER_assume(me != 0);
    thread_env[TEB_THREAD_ID / 4u] = me;
    return me;
}

/* cbmc::proof */
void kernelbase_last_error(void) {
    DWORD code = nondet_dword();
    DWORD thread = nondet_dword();
    DWORD process = nondet_dword();
    thread_env[TEB_THREAD_ID / 4u] = thread;
    thread_env[TEB_PROCESS_ID / 4u] = process;
    SetLastError(code);
    __CPROVER_assert(GetLastError() == code, "SetLastError で書いた値を GetLastError が返す");
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == code, "最後のエラーは TEB+0x34");
    __CPROVER_assert(GetCurrentThreadId() == thread && GetCurrentProcessId() == process, "他の欄を変えない");
}

/* cbmc::proof */
void kernelbase_thread_ids(void) {
    DWORD thread = nondet_dword();
    DWORD process = nondet_dword();
    DWORD error = nondet_dword();
    thread_env[TEB_THREAD_ID / 4u] = thread;
    thread_env[TEB_PROCESS_ID / 4u] = process;
    thread_env[TEB_LAST_ERROR / 4u] = error;
    __CPROVER_assert(GetCurrentThreadId() == thread, "スレッドの ID は TEB+0x24");
    __CPROVER_assert(GetCurrentProcessId() == process, "プロセスの ID は TEB+0x20");
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == error, "最後のエラーを変えない");
}

/* cbmc::proof */
void kernelbase_clock(void) {
    DWORD tick = nondet_dword();
    DWORD millis = nondet_dword();
    DWORD error = nondet_dword();
    thread_env[TEB_TICK_COUNT / 4u] = tick;
    thread_env[TEB_TIME_MILLIS / 4u] = millis;
    thread_env[TEB_LAST_ERROR / 4u] = error;
    __CPROVER_assert(GetTickCount() == tick, "GetTickCount は TEB+0xB4");
    __CPROVER_assert(timeGetTime() == millis, "timeGetTime は TEB+0xB8");
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == error, "最後のエラーを変えない");
    __CPROVER_assert(thread_env[TEB_TICK_COUNT / 4u] == tick && thread_env[TEB_TIME_MILLIS / 4u] == millis, "時計の値を変えない");
}

/* プロセス環境 (PEB) の初めの 16 バイト。 */
static unsigned char process_env[16];

/* cbmc::proof */
void kernelbase_debugger_present(void) {
    unsigned char being_debugged = (unsigned char)nondet_dword();
    DWORD error = nondet_dword();
    process_env[PEB_BEING_DEBUGGED] = being_debugged;
    thread_env[TEB_PEB / 4u] = (DWORD)process_env;
    thread_env[TEB_LAST_ERROR / 4u] = error;
    __CPROVER_assert(IsDebuggerPresent() == (BOOL)being_debugged, "PEB の BeingDebugged の 1 バイトを返す");
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == error, "最後のエラーを変えない");
}

/* TLS の追加の欄 (1024 個)。 */
static DWORD expansion_slots[TLS_ALL - TLS_DIRECT];

/* 追加の欄があるか無いかを選び、スレッド環境から指す。あるか。 */
static BOOL choose_expansion(void) {
    BOOL present = nondet_int() ? TRUE : FALSE;
    thread_env[TEB_TLS_EXPANSION / 4u] = present ? (DWORD)expansion_slots : 0u;
    return present;
}

/* cbmc::proof */
void kernelbase_tls_get_value(void) {
    DWORD index = nondet_dword();
    BOOL present = choose_expansion();
    DWORD stored = nondet_dword();
    LPVOID got;
    if (index < TLS_DIRECT) {
        thread_env[TEB_TLS_SLOTS / 4u + index] = stored;
    } else if (index < TLS_ALL && present) {
        expansion_slots[index - TLS_DIRECT] = stored;
    }
    thread_env[TEB_LAST_ERROR / 4u] = nondet_dword();
    got = TlsGetValue(index);
    if (index < TLS_DIRECT || (index < TLS_ALL && present)) {
        __CPROVER_assert((DWORD)got == stored && thread_env[TEB_LAST_ERROR / 4u] == ERROR_SUCCESS, "書いた値を返し、最後のエラーを 0 にする");
    } else if (index < TLS_ALL) {
        __CPROVER_assert(got == 0 && thread_env[TEB_LAST_ERROR / 4u] == ERROR_SUCCESS, "まだ書いていない追加の番号は 0 で、最後のエラーを 0 にする");
    } else {
        __CPROVER_assert(got == 0 && thread_env[TEB_LAST_ERROR / 4u] == ERROR_INVALID_PARAMETER, "1088 以上の番号は 0 と ERROR_INVALID_PARAMETER");
    }
}

/* cbmc::proof */
void kernelbase_tls_set_value(void) {
    DWORD index = nondet_dword();
    LPVOID value = (LPVOID)nondet_dword();
    BOOL present = choose_expansion();
    DWORD error = nondet_dword();
    BOOL result;
    expand_result = nondet_int() ? TRUE : FALSE;
    thread_env[TEB_LAST_ERROR / 4u] = error;
    result = TlsSetValue(index, value);
    if (index < TLS_DIRECT) {
        __CPROVER_assert(result == TRUE && thread_env[TEB_TLS_SLOTS / 4u + index] == (DWORD)value, "直接の欄へ書いて TRUE");
        __CPROVER_assert(expand_calls == 0 && thread_env[TEB_LAST_ERROR / 4u] == error, "互換層を呼ばず、最後のエラーを変えない");
    } else if (index < TLS_ALL && present) {
        __CPROVER_assert(result == TRUE && expansion_slots[index - TLS_DIRECT] == (DWORD)value, "追加の欄へ書いて TRUE");
        __CPROVER_assert(expand_calls == 0 && thread_env[TEB_LAST_ERROR / 4u] == error, "互換層を呼ばず、最後のエラーを変えない");
    } else if (index < TLS_ALL) {
        __CPROVER_assert(expand_calls == 1 && expand_index == index && expand_value == value, "初めて追加の番号へ書くときだけ、欄を取る互換層を一度呼ぶ");
        __CPROVER_assert(result == expand_result, "互換層の答えを返す");
    } else {
        __CPROVER_assert(result == FALSE && thread_env[TEB_LAST_ERROR / 4u] == ERROR_INVALID_PARAMETER && expand_calls == 0, "1088 以上の番号は FALSE と ERROR_INVALID_PARAMETER");
    }
}

/* cbmc::proof */
void kernelbase_critsec_enter(void) {
    DWORD me = caller();
    CRITICAL_SECTION section = consistent_section();
    CRITICAL_SECTION before = section;
    DWORD old = (DWORD)before.lock_count;
    LONG status;
    /* 他のスレッドが持つなら、起こされていないスレッドが無い (起こされて入り直す途中のスレッドが無い)。 */
    if (!(old & UNLOCKED) && before.owning_thread != me) {
        __CPROVER_assume(old & NONE_WOKEN);
    }
    status = EnterCriticalSection(&section);
    __CPROVER_assert(status == STATUS_SUCCESS, "EAX は STATUS_SUCCESS (0)");
    __CPROVER_assert(section.owning_thread == me, "入ったスレッドが持ち主");
    __CPROVER_assert(!((DWORD)section.lock_count & UNLOCKED), "持ち主のビットを落とす");
    __CPROVER_assert(unsupported_calls == 0 && wake_calls == 0, "入るだけでは止めも起こしもしない");
    if (old & UNLOCKED) {
        __CPROVER_assert(section.recursion_count == 1 && (DWORD)section.lock_count == (old & ~(DWORD)UNLOCKED) && wait_calls == 0, "持ち主が無ければ待たずに入り、回数 1");
    } else if (before.owning_thread == me) {
        __CPROVER_assert(section.recursion_count == before.recursion_count + 1 && section.lock_count == before.lock_count && wait_calls == 0, "自分が持ち主なら回数を一つ足す");
    } else {
        __CPROVER_assert(wait_calls == 1 && section.recursion_count == 1, "他のスレッドが持つなら一度待ち、起こされて入る");
        __CPROVER_assert((DWORD)section.lock_count == old, "待つ数から抜け、起こしたスレッドの印を戻す (待つ前と同じ LockCount)");
        __CPROVER_assert(section.lock_semaphore == CONTENDED, "一度でも待ったセクションの LockSemaphore は -1");
    }
}

/* cbmc::proof */
void kernelbase_critsec_try_enter(void) {
    DWORD me = caller();
    CRITICAL_SECTION section = consistent_section();
    CRITICAL_SECTION before = section;
    DWORD old = (DWORD)before.lock_count;
    BOOL entered = TryEnterCriticalSection(&section);
    __CPROVER_assert(wait_calls == 0 && wake_calls == 0 && unsupported_calls == 0, "待たない");
    if (old & UNLOCKED) {
        __CPROVER_assert(entered == TRUE && section.owning_thread == me && section.recursion_count == 1 && (DWORD)section.lock_count == (old & ~(DWORD)UNLOCKED), "持ち主が無ければ入って TRUE");
    } else if (before.owning_thread == me) {
        __CPROVER_assert(entered == TRUE && section.recursion_count == before.recursion_count + 1 && section.lock_count == before.lock_count, "自分が持ち主なら回数を足して TRUE");
    } else {
        __CPROVER_assert(entered == FALSE && section.owning_thread == before.owning_thread && section.recursion_count == before.recursion_count && section.lock_count == before.lock_count, "他のスレッドが持つなら何も変えずに FALSE");
    }
}

/* cbmc::proof */
void kernelbase_critsec_leave(void) {
    DWORD me = caller();
    CRITICAL_SECTION section = consistent_section();
    CRITICAL_SECTION before = section;
    DWORD old = (DWORD)before.lock_count;
    LONG status = LeaveCriticalSection(&section);
    __CPROVER_assert(status == STATUS_SUCCESS, "EAX は STATUS_SUCCESS (0)");
    __CPROVER_assert(wait_calls == 0, "抜けるときは待たない");
    if ((old & UNLOCKED) || before.owning_thread != me) {
        __CPROVER_assert(unsupported_calls == 1 && wake_calls == 0, "持っていないスレッドが抜けるのは止める");
        __CPROVER_assert(section.owning_thread == before.owning_thread && section.recursion_count == before.recursion_count && section.lock_count == before.lock_count, "止めるときは何も変えない");
    } else if (before.recursion_count > 1) {
        __CPROVER_assert(unsupported_calls == 0 && wake_calls == 0, "入り直した分を抜けるだけ");
        __CPROVER_assert(section.owning_thread == me && section.recursion_count == before.recursion_count - 1 && section.lock_count == before.lock_count, "回数を一つ減らす");
    } else {
        DWORD waiters = (~old) >> 2;
        BOOL wake = waiters != 0 && (old & NONE_WOKEN);
        __CPROVER_assert(unsupported_calls == 0 && section.owning_thread == 0 && section.recursion_count == 0, "持ち主と回数を外す");
        __CPROVER_assert(wake_calls == (wake ? 1 : 0), "待つスレッドがあり、起こしたスレッドが無いときだけ一つ起こす");
        __CPROVER_assert((DWORD)section.lock_count == ((old | UNLOCKED) & ~(wake ? (DWORD)NONE_WOKEN : 0u)), "持ち主のビットを戻し、起こしたら起こしたスレッドの印を落とす");
    }
}

/* cbmc::proof */
void kernelbase_peek_message(void) {
    DWORD message[7];
    DWORD i;
    DWORD hwnd = nondet_dword();
    UINT first = nondet_dword();
    UINT last = nondet_dword();
    UINT flags = nondet_dword();
    DWORD quiet = nondet_dword();
    DWORD window = nondet_dword();
    DWORD last_error = nondet_dword();
    BOOL result;
    for (i = 0; i < 7u; i++) {
        message[i] = nondet_dword();
    }
    DWORD before[7];
    for (i = 0; i < 7u; i++) {
        before[i] = message[i];
    }
    peek_result = nondet_int();
    thread_env[TEB_PEEK_EMPTY / 4u] = quiet;
    thread_env[TEB_PEEK_WINDOW / 4u] = window;
    thread_env[TEB_LAST_ERROR / 4u] = last_error;
    result = PeekMessageA(message, (HWND)hwnd, first, last, flags);
    if (hwnd == window && (flags & ~(PM_REMOVE | PM_NOYIELD)) == 0 && quiet != 0) {
        __CPROVER_assert(result == FALSE && peek_calls == 0, "印があり、空と確かめた hwnd で扱う旗だけの呼び出しは互換層へ入らずに FALSE");
        for (i = 0; i < 7u; i++) {
            __CPROVER_assert(message[i] == before[i], "MSG に触れない");
        }
    } else {
        __CPROVER_assert(peek_calls == 1 && result == peek_result, "他は互換層を一度呼んでその値を返す");
        __CPROVER_assert(peek_msg == message && peek_hwnd == (HWND)hwnd && peek_first == first && peek_last == last && peek_flags == flags, "同じ引数で呼ぶ");
    }
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == last_error && thread_env[TEB_PEEK_EMPTY / 4u] == quiet && thread_env[TEB_PEEK_WINDOW / 4u] == window, "最後のエラーと印は変えない");
}
