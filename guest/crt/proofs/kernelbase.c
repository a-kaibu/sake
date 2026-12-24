/*
 * guest/crt/kernelbase.c の関数の証明 (CBMC。`sake-ci kani` が Kani に同梱の cbmc で一つずつ動かす)。ビルドする DLL と同じ本体を取り込み、スレッド環境 (TEB) と
 * 互換層の口 (SectionWait・SectionWake・TlsExpand・PeekMessageHost・CrtUnsupported) だけをここで置く。
 *
 * 証明の印: `/\* cbmc::proof unwind(回る回数の上限) *\/` の次の行が `void 名前(void) {`。
 */
#define SAKE_PROOF 1
#include "../kernelbase.c"

DWORD nondet_dword(void);
int nondet_int(void);

/* 番地の幅の任意の語。 */
static UINT_PTR nondet_word(void) {
#ifdef _WIN64
    return (UINT_PTR)nondet_dword() << 32 | nondet_dword();
#else
    return nondet_dword();
#endif
}

/* スレッド環境 (TLS の追加の欄の指し先、32 ビットは 0xF94、x64 は 0x1780 まで)。 */
#define TEB_BYTES 0x1800u
static DWORD thread_env[TEB_BYTES / 4u];

static DWORD teb(DWORD offset) {
    __CPROVER_assert(offset % 4u == 0 && offset < TEB_BYTES, "スレッド環境の中の 4 バイトの欄だけを読む");
    return thread_env[offset / 4u];
}

static void set_teb(DWORD offset, DWORD value) {
    __CPROVER_assert(offset % 4u == 0 && offset < TEB_BYTES, "スレッド環境の中の 4 バイトの欄だけを書く");
    thread_env[offset / 4u] = value;
}

/* int3 を実行した回数。 */
static int break_calls;

static void break_here(void) {
    break_calls++;
}

static UINT_PTR teb_word(DWORD offset) {
#ifdef _WIN64
    return (UINT_PTR)teb(offset + 4u) << 32 | teb(offset);
#else
    return teb(offset);
#endif
}

static void set_teb_word(DWORD offset, UINT_PTR value) {
    set_teb(offset, (DWORD)value);
#ifdef _WIN64
    set_teb(offset + 4u, (DWORD)(value >> 32));
#endif
}

/* 互換層の口を呼んだ回数と引数。 */
static int unsupported_calls;
static int wait_calls;
static int wake_calls;
static int expand_calls;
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

/* TLS の追加の欄 (1024 個)。 */
static UINT_PTR expansion_slots[TLS_ALL - TLS_DIRECT];

BOOL WINAPI TlsExpand(void) {
    expand_calls++;
    if (expand_result) {
        set_teb_word(FIELD(TLS_EXPANSION), (UINT_PTR)expansion_slots);
    }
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
    section.debug_info = nondet_word();
    section.lock_count = (LONG)lock_count;
    section.recursion_count = nondet_dword();
    section.owning_thread = nondet_word();
    section.lock_semaphore = nondet_word();
    section.spin_count = nondet_word();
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
    thread_env[FIELD(THREAD_ID) / 4u] = me;
    return me;
}

/* 範囲: kernelbase.c の SetLastError・GetLastError (CBMC)。任意の 32 ビットのエラーコードと TEB の他の欄。TEB は 6 KiB の配列で置き、fs の読み書き (インラインアセンブリ) を除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_last_error(void) {
    DWORD code = nondet_dword();
    DWORD thread = nondet_dword();
    DWORD process = nondet_dword();
    thread_env[FIELD(THREAD_ID) / 4u] = thread;
    thread_env[FIELD(PROCESS_ID) / 4u] = process;
    SetLastError(code);
    __CPROVER_assert(GetLastError() == code, "SetLastError で書いた値を GetLastError が返す");
    __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == code, "最後のエラーは TEB+0x34 (TEB64+0x68)");
    __CPROVER_assert(GetCurrentThreadId() == thread && GetCurrentProcessId() == process, "他の欄を変えない");
}

/* 範囲: kernelbase.c の GetCurrentThreadId・GetCurrentProcessId (CBMC)。任意の 32 ビットの ID と最後のエラー。fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_thread_ids(void) {
    DWORD thread = nondet_dword();
    DWORD process = nondet_dword();
    DWORD error = nondet_dword();
    thread_env[FIELD(THREAD_ID) / 4u] = thread;
    thread_env[FIELD(PROCESS_ID) / 4u] = process;
    thread_env[FIELD(LAST_ERROR) / 4u] = error;
    __CPROVER_assert(GetCurrentThreadId() == thread, "スレッドの ID は TEB+0x24 (TEB64+0x48)");
    __CPROVER_assert(GetCurrentProcessId() == process, "プロセスの ID は TEB+0x20 (TEB64+0x40)");
    __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == error, "最後のエラーを変えない");
}

#ifndef _WIN64
/* 範囲: kernelbase.c の GetTickCount・timeGetTime (CBMC)。スレッド環境に置いた任意の 32 ビットの値と最後のエラー。値を置く互換層 (show_clock) と fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_clock(void) {
    DWORD tick = nondet_dword();
    DWORD millis = nondet_dword();
    DWORD error = nondet_dword();
    thread_env[TEB_TICK_COUNT / 4u] = tick;
    thread_env[TEB_TIME_MILLIS / 4u] = millis;
    thread_env[FIELD(LAST_ERROR) / 4u] = error;
    __CPROVER_assert(GetTickCount() == tick, "GetTickCount は TEB+0xB4");
    __CPROVER_assert(timeGetTime() == millis, "timeGetTime は TEB+0xB8");
    __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == error, "最後のエラーを変えない");
    __CPROVER_assert(thread_env[TEB_TICK_COUNT / 4u] == tick && thread_env[TEB_TIME_MILLIS / 4u] == millis, "時計の値を変えない");
}
#endif

/* プロセス環境 (PEB) の初めの 16 バイト。 */
static unsigned char process_env[16];

/* 範囲: kernelbase.c の IsDebuggerPresent (CBMC)。PEB の BeingDebugged の任意の 1 バイトと任意の最後のエラー。fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_debugger_present(void) {
    unsigned char being_debugged = (unsigned char)nondet_dword();
    DWORD error = nondet_dword();
    process_env[PEB_BEING_DEBUGGED] = being_debugged;
    set_teb_word(FIELD(PEB), (UINT_PTR)process_env);
    thread_env[FIELD(LAST_ERROR) / 4u] = error;
    __CPROVER_assert(IsDebuggerPresent() == (BOOL)being_debugged, "PEB の BeingDebugged の 1 バイトを返す");
    __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == error, "最後のエラーを変えない");
}

/* 範囲: kernelbase.c の DebugBreak (CBMC)。任意の最後のエラー。int3 (インラインアセンブリ) の起こす例外は guest/kernmisc.c の縦断試験。 */
/* cbmc::proof unwind(4) */
void kernelbase_debug_break(void) {
    DWORD error = nondet_dword();
    thread_env[TEB_LAST_ERROR / 4u] = error;
    break_calls = 0;
    DebugBreak();
    __CPROVER_assert(break_calls == 1, "int3 を一度だけ実行する");
    __CPROVER_assert(thread_env[TEB_LAST_ERROR / 4u] == error, "最後のエラーを変えない");
}

/* 追加の欄があるか無いかを選び、スレッド環境から指す。あるか。 */
static BOOL choose_expansion(void) {
    BOOL present = nondet_int() ? TRUE : FALSE;
    set_teb_word(FIELD(TLS_EXPANSION), present ? (UINT_PTR)expansion_slots : 0u);
    return present;
}

/* 範囲: kernelbase.c の TlsGetValue (CBMC)。任意の 32 ビットの番号、任意の値、追加の欄の有無、任意の最後のエラー。fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_tls_get_value(void) {
    DWORD index = nondet_dword();
    BOOL present = choose_expansion();
    UINT_PTR stored = nondet_word();
    LPVOID got;
    if (index < TLS_DIRECT) {
        set_teb_word(FIELD(TLS_SLOTS) + index * sizeof(UINT_PTR), stored);
    } else if (index < TLS_ALL && present) {
        expansion_slots[index - TLS_DIRECT] = stored;
    }
    thread_env[FIELD(LAST_ERROR) / 4u] = nondet_dword();
    got = TlsGetValue(index);
    if (index < TLS_DIRECT || (index < TLS_ALL && present)) {
        __CPROVER_assert((UINT_PTR)got == stored && thread_env[FIELD(LAST_ERROR) / 4u] == ERROR_SUCCESS, "書いた値を返し、最後のエラーを 0 にする");
    } else if (index < TLS_ALL) {
        __CPROVER_assert(got == 0 && thread_env[FIELD(LAST_ERROR) / 4u] == ERROR_SUCCESS, "まだ書いていない追加の番号は 0 で、最後のエラーを 0 にする");
    } else {
        __CPROVER_assert(got == 0 && thread_env[FIELD(LAST_ERROR) / 4u] == ERROR_INVALID_PARAMETER, "1088 以上の番号は 0 と ERROR_INVALID_PARAMETER");
    }
}

/* 範囲: kernelbase.c の TlsSetValue (CBMC)。任意の 32 ビットの番号と値、追加の欄の有無、TlsExpand の任意の答え。TlsExpand の中身 (Rust 側) と fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_tls_set_value(void) {
    DWORD index = nondet_dword();
    LPVOID value = (LPVOID)nondet_word();
    BOOL present = choose_expansion();
    DWORD error = nondet_dword();
    BOOL result;
    expand_result = nondet_int() ? TRUE : FALSE;
    thread_env[FIELD(LAST_ERROR) / 4u] = error;
    result = TlsSetValue(index, value);
    if (index < TLS_DIRECT) {
        __CPROVER_assert(result == TRUE && teb_word(FIELD(TLS_SLOTS) + index * sizeof(UINT_PTR)) == (UINT_PTR)value, "直接の欄へ書いて TRUE");
        __CPROVER_assert(expand_calls == 0 && thread_env[FIELD(LAST_ERROR) / 4u] == error, "互換層を呼ばず、最後のエラーを変えない");
    } else if (index < TLS_ALL && present) {
        __CPROVER_assert(result == TRUE && expansion_slots[index - TLS_DIRECT] == (UINT_PTR)value, "追加の欄へ書いて TRUE");
        __CPROVER_assert(expand_calls == 0 && thread_env[FIELD(LAST_ERROR) / 4u] == error, "互換層を呼ばず、最後のエラーを変えない");
    } else if (index < TLS_ALL) {
        __CPROVER_assert(expand_calls == 1 && result == expand_result, "初めて追加の番号へ書くときだけ、欄を取る互換層を一度呼び、その答えを返す");
        __CPROVER_assert(expansion_slots[index - TLS_DIRECT] == (expand_result ? (UINT_PTR)value : 0u), "取れた欄にだけ書く");
        __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == error, "最後のエラーを変えない (取れないときの番号は互換層が置く)");
    } else {
        __CPROVER_assert(result == FALSE && thread_env[FIELD(LAST_ERROR) / 4u] == ERROR_INVALID_PARAMETER && expand_calls == 0, "1088 以上の番号は FALSE と ERROR_INVALID_PARAMETER");
    }
}

/* 範囲: kernelbase.c の EnterCriticalSection (CBMC)。一貫した任意の RTL_CRITICAL_SECTION (待つ数 2^20 未満) と任意の呼ぶスレッド。他のスレッドが持つときは一度待ち、その間に持ち主が抜けて起こす。並行に動く他のスレッドの割り込みと fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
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

/* 範囲: kernelbase.c の TryEnterCriticalSection (CBMC)。一貫した任意の RTL_CRITICAL_SECTION と任意の呼ぶスレッド。並行に動く他のスレッドと fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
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

/* 範囲: kernelbase.c の LeaveCriticalSection (CBMC)。一貫した任意の RTL_CRITICAL_SECTION と任意の呼ぶスレッド (持っていないスレッドを含む)。並行に動く他のスレッドと fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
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

#ifndef _WIN64
/* 範囲: kernelbase.c の PeekMessageA (CBMC)。任意の hwnd・番号の範囲・旗・印・最後のエラー・MSG と PeekMessageHost の任意の答え。互換層の PeekMessageHost の中身 (Rust 側、ゲスト peekquiet と user_message_filter) と fs の読み書きを除く。 */
/* cbmc::proof unwind(8) */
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
    thread_env[FIELD(LAST_ERROR) / 4u] = last_error;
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
    __CPROVER_assert(thread_env[FIELD(LAST_ERROR) / 4u] == last_error && thread_env[TEB_PEEK_EMPTY / 4u] == quiet && thread_env[TEB_PEEK_WINDOW / 4u] == window, "最後のエラーと印は変えない");
}
#endif

/*
 * 待つスレッドの列 (crates/sake/src/win/kernel32/park.rs) の口。ParkEnter は語を比べて変え、ParkWait は待つ間に起きる
 * こと (錠なら持ち主が手放す、一度だけの初期化なら始めたスレッドが終える) を `park_word` の語に起こす。
 */
static int enter_calls;
static BOOL enter_exclusive;
static DWORD enter_word;
static volatile UINT_PTR *enter_address;
static int park_waits;
static volatile UINT_PTR *park_word;
static UINT_PTR park_word_after;
static BOOL park_result;
static DWORD park_milliseconds;
static DWORD park_mark;
static int park_wakes;
static volatile UINT_PTR *woken_address;
static DWORD woken_how;
static DWORD woken_mark;
static DWORD raised_status;
static int raise_calls;
/* 条件変数で眠るときに見る錠 (眠る前に手放してある)。 */
static volatile UINT_PTR *watched_lock;
static UINT_PTR watched_lock_asleep;
static CRITICAL_SECTION *watched_section;
static UINT_PTR watched_owner_asleep;

BOOL WINAPI ParkEnter(volatile UINT_PTR *address, DWORD expected, DWORD desired, BOOL exclusive) {
    __CPROVER_assert(*address == expected, "並行に動くスレッドが無ければ、読んだままの語で列に加わる");
    enter_calls++;
    enter_address = address;
    enter_exclusive = exclusive;
    enter_word = desired;
    *address = desired;
    return TRUE;
}

static BOOL matching_result;

BOOL WINAPI ParkMatching(const volatile void *address, const volatile void *compare, DWORD size) {
    __CPROVER_assert(size == 1 || size == 2 || size == 4 || size == 8, "扱う大きさだけを互換層へ渡す");
    (void)compare;
    if (!matching_result) {
        return FALSE;
    }
    enter_calls++;
    enter_address = (volatile UINT_PTR *)address;
    return TRUE;
}

BOOL WINAPI ParkWait(volatile UINT_PTR *address, DWORD milliseconds, DWORD mark) {
    __CPROVER_assert(enter_calls == park_waits + 1 && address == enter_address, "列に加わった番地で、一度だけ待つ");
    park_waits++;
    park_milliseconds = milliseconds;
    park_mark = mark;
    if (watched_lock) {
        watched_lock_asleep = *watched_lock;
    }
    if (watched_section) {
        watched_owner_asleep = watched_section->owning_thread;
    }
    if (park_word) {
        *park_word = park_word_after;
    }
    return milliseconds == INFINITE ? TRUE : park_result;
}

void WINAPI ParkWake(volatile UINT_PTR *address, DWORD how, DWORD mark) {
    park_wakes++;
    woken_address = address;
    woken_how = how;
    woken_mark = mark;
}

void WINAPI RaiseStatus(DWORD status) {
    raise_calls++;
    raised_status = status;
}

static int failure_calls;
static DWORD failure_status;
static DWORD failure_offset;

void WINAPI ReportFailure(DWORD status, const volatile unsigned char *byte) {
    failure_calls++;
    failure_status = status;
    failure_offset = __CPROVER_POINTER_OFFSET(byte);
}

/* 一貫した錠の語: 空き、排他、共有 (2^20 未満のスレッド) と、待つスレッドの印。 */
static UINT_PTR consistent_lock(void) {
    UINT_PTR word = nondet_word();
    UINT_PTR share = word / RW_SHARE;
    __CPROVER_assume((word % RW_SHARE & ~(RW_LOCKED | RW_WAITED)) == 0 && share < (1u << 20));
    __CPROVER_assume(share == 0 || (word & RW_LOCKED));
    return word;
}

/* 待たずに入れるか: 空きか、待つスレッドの無い共有に共有で入る。 */
static BOOL enterable(UINT_PTR word, BOOL exclusive) {
    return !(word & RW_LOCKED) || (!exclusive && word >= RW_SHARE && !(word & RW_WAITED)) ? TRUE : FALSE;
}

static UINT_PTR held(UINT_PTR word, BOOL exclusive) {
    return exclusive ? word | RW_LOCKED : (word + RW_SHARE) | RW_LOCKED;
}

/* 範囲: kernelbase.c の TryAcquireSRWLockExclusive・Shared (CBMC)。一貫した任意の語 (共有 2^20 未満) と任意の最後のエラー。並行に動く他のスレッドと fs の読み書きを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_srw_try(void) {
    volatile UINT_PTR lock = consistent_lock();
    UINT_PTR before = lock;
    BOOL exclusive = nondet_int() ? TRUE : FALSE;
    DWORD error = nondet_dword();
    BOOL got;
    set_teb(FIELD(LAST_ERROR), error);
    got = exclusive ? TryAcquireSRWLockExclusive(&lock) : TryAcquireSRWLockShared(&lock);
    __CPROVER_assert(got == enterable(before, exclusive), "空きか、待つスレッドの無い共有への共有だけが入れる");
    __CPROVER_assert(lock == (got ? held(before, exclusive) : before), "入れば語を足し、入れなければ変えない");
    __CPROVER_assert(enter_calls == 0 && park_waits == 0 && raise_calls == 0, "待たない");
    __CPROVER_assert(teb(FIELD(LAST_ERROR)) == error, "最後のエラーを変えない");
}

/* 範囲: kernelbase.c の AcquireSRWLockExclusive・Shared (CBMC)。一貫した任意の語。入れなければ一度待ち、その間に持ち主が手放す。並行に動く他のスレッドの割り込みを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_srw_acquire(void) {
    volatile UINT_PTR lock = consistent_lock();
    UINT_PTR before = lock;
    BOOL exclusive = nondet_int() ? TRUE : FALSE;
    /* 待つ間に持ち主が手放す。他に待つスレッドがあれば印は残る。 */
    park_word = &lock;
    park_word_after = nondet_int() ? RW_WAITED : 0u;
    if (exclusive) {
        AcquireSRWLockExclusive(&lock);
    } else {
        AcquireSRWLockShared(&lock);
    }
    if (enterable(before, exclusive)) {
        __CPROVER_assert(park_waits == 0 && lock == held(before, exclusive), "入れるなら待たずに取る");
    } else {
        __CPROVER_assert(enter_calls == 1 && park_waits == 1 && park_milliseconds == INFINITE && park_mark == RW_WAITED, "入れなければ一度だけ期限なしで待つ");
        __CPROVER_assert(enter_address == &lock && enter_exclusive == exclusive && enter_word == (before | RW_WAITED), "待つスレッドの印を立て、錠の列に取り方と共に並ぶ");
        __CPROVER_assert(lock == held(park_word_after, exclusive), "起きて取り直す");
    }
    __CPROVER_assert(park_wakes == 0 && raise_calls == 0, "取るときは起こさない");
}

/* 範囲: kernelbase.c の ReleaseSRWLockExclusive・Shared (CBMC)。取り方と合う一貫した任意の語と、誰も持っていない語。取り方の違う手放しは guest/srwlock.c の縦断試験、並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_srw_release(void) {
    volatile UINT_PTR lock = consistent_lock();
    UINT_PTR before = lock;
    UINT_PTR share = before / RW_SHARE;
    BOOL exclusive = nondet_int() ? TRUE : FALSE;
    if (exclusive) {
        ReleaseSRWLockExclusive(&lock);
        __CPROVER_assert(raise_calls == 0 && lock == before - RW_LOCKED, "排他で手放すと、持ち方によらず 1 を引く");
        __CPROVER_assert(park_wakes == (before & RW_WAITED ? 1 : 0), "待つスレッドがあるときだけ一度起こす");
    } else {
        ReleaseSRWLockShared(&lock);
        if (!(before & RW_LOCKED)) {
            __CPROVER_assert(raise_calls == 1 && raised_status == STATUS_RESOURCE_NOT_OWNED && lock == before && park_wakes == 0, "誰も持っていなければ例外で、何も変えない");
        } else if (share > 1 || before == RW_LOCKED) {
            __CPROVER_assert(lock == before - RW_SHARE && park_wakes == 0 && raise_calls == 0, "他に共有のスレッドが残るか、待つスレッドの無い排他なら数を引くだけ");
        } else {
            __CPROVER_assert(lock == (before & RW_WAITED) && raise_calls == 0, "最後の一つが手放せば空く");
            __CPROVER_assert(park_wakes == (before & RW_WAITED ? 1 : 0), "待つスレッドがあるときだけ一度起こす");
        }
    }
    __CPROVER_assert(park_wakes == 0 || (woken_address == &lock && woken_how == PARK_LOCK && woken_mark == RW_WAITED), "錠の起こし方で起こす");
}

/* 範囲: kernelbase.c の SleepConditionVariableCS・SRW (CBMC)。任意の時間・旗・起こされたか・最後のエラー、一度入った待つスレッドの無いセクションか錠。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_condition_sleep(void) {
    volatile UINT_PTR variable = nondet_int() ? CONDITION_WAITED : 0u;
    volatile UINT_PTR lock;
    CRITICAL_SECTION section = consistent_section();
    DWORD me = caller();
    DWORD milliseconds = nondet_dword();
    DWORD flags = nondet_dword();
    DWORD error = nondet_dword();
    BOOL use_section = nondet_int() ? TRUE : FALSE;
    BOOL got;
    set_teb(FIELD(LAST_ERROR), error);
    park_result = nondet_int() ? TRUE : FALSE;
    if (use_section) {
        /* 一度だけ入り、待つスレッドの無いセクション。 */
        section.lock_count = ~UNLOCKED;
        section.owning_thread = me;
        section.recursion_count = 1;
        watched_section = &section;
        got = SleepConditionVariableCS(&variable, &section, milliseconds);
        __CPROVER_assert(watched_owner_asleep == 0, "セクションを抜けてから眠る");
        __CPROVER_assert(section.owning_thread == me && section.recursion_count == 1, "起きて入り直す");
    } else {
        lock = flags ? RW_SHARE | RW_LOCKED : RW_LOCKED;
        watched_lock = &lock;
        got = SleepConditionVariableSRW(&variable, &lock, milliseconds, flags);
        __CPROVER_assert(lock == (flags ? RW_SHARE | RW_LOCKED : RW_LOCKED), "終わりには同じ取り方で持っている");
        if (flags > 1u) {
            __CPROVER_assert(!got && enter_calls == 0 && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER, "知らない旗は眠らずに断る");
            return;
        }
        __CPROVER_assert(watched_lock_asleep == 0, "錠を手放してから眠る");
    }
    __CPROVER_assert(enter_calls == 1 && park_waits == 1 && enter_address == &variable && enter_word == CONDITION_WAITED && park_milliseconds == milliseconds && park_mark == CONDITION_WAITED, "変数の列に加わり、渡した時間まで一度だけ眠る");
    __CPROVER_assert(got == (milliseconds == INFINITE ? TRUE : park_result), "起こされれば TRUE、時間切れなら FALSE");
    __CPROVER_assert(teb(FIELD(LAST_ERROR)) == (got ? ERROR_SUCCESS : ERROR_TIMEOUT), "最後のエラーは、起こされれば 0、時間切れなら ERROR_TIMEOUT");
}

/* 範囲: kernelbase.c の InitializeConditionVariable・InitializeSRWLock・InitOnceInitialize (CBMC)。任意の前の語と最後のエラー。 */
/* cbmc::proof unwind(4) */
void condition_variable_init(void) {
    DWORD error = nondet_dword();
    volatile UINT_PTR words[3] = {0x11111111u, nondet_word(), 0x22222222u};
    BOOL kind = nondet_int() % 3;
    set_teb(FIELD(LAST_ERROR), error);
    if (kind == 0) {
        InitializeConditionVariable(&words[1]);
    } else if (kind == 1) {
        InitializeSRWLock(&words[1]);
    } else {
        InitOnceInitialize(&words[1]);
    }
    __CPROVER_assert(words[0] == 0x11111111u && words[1] == 0 && words[2] == 0x22222222u, "語を 0 にし、前後は変えない");
    __CPROVER_assert(teb(FIELD(LAST_ERROR)) == error, "最後のエラーを変えない");
}

/* 範囲: kernelbase.c の WakeConditionVariable・WakeAllConditionVariable (CBMC)。任意の語。 */
/* cbmc::proof unwind(4) */
void kernelbase_condition_wake(void) {
    volatile UINT_PTR variable = nondet_word();
    BOOL all = nondet_int() ? TRUE : FALSE;
    UINT_PTR before = variable;
    if (all) {
        WakeAllConditionVariable(&variable);
    } else {
        WakeConditionVariable(&variable);
    }
    __CPROVER_assert(park_wakes == (before != 0 ? 1 : 0) && variable == before, "待つスレッドの無い (0 の) 変数では互換層を呼ばない");
    __CPROVER_assert(before == 0 || (woken_address == &variable && woken_how == (all ? PARK_ALL : PARK_ONE) && woken_mark == CONDITION_WAITED), "一つか全てを起こす");
}

/* 範囲: kernelbase.c の WaitOnAddress (CBMC)。任意の値・比べる値・大きさ・時間・最後のエラー・互換層の答え。8 バイトの値の比べ方は park.rs と guest/waitaddr.c、並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_address_wait(void) {
    volatile DWORD seen[2] = {nondet_dword(), nondet_dword()};
    DWORD compare[2] = {nondet_dword(), nondet_dword()};
    DWORD before[2] = {seen[0], seen[1]};
    UINT_PTR size = nondet_word();
    DWORD milliseconds = nondet_dword();
    DWORD error = nondet_dword();
    /* 8 バイトは互換層だけが比べる。 */
    DWORD bits = size == 1 ? 0xFFu : size == 2 ? 0xFFFFu : size == 4 ? 0xFFFFFFFFu : 0u;
    BOOL different = (seen[0] ^ compare[0]) & bits ? TRUE : FALSE;
    BOOL got;
    set_teb(FIELD(LAST_ERROR), error);
    park_result = nondet_int() ? TRUE : FALSE;
    matching_result = nondet_int() ? TRUE : FALSE;
    got = WaitOnAddress(seen, compare, size, milliseconds);
    __CPROVER_assert(seen[0] == before[0] && seen[1] == before[1], "待つ値は変えない");
    if (size != 1 && size != 2 && size != 4 && size != 8) {
        __CPROVER_assert(!got && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER && enter_calls == 0, "他の大きさは断る");
        return;
    }
    if (different || !matching_result) {
        __CPROVER_assert(got && park_waits == 0 && teb(FIELD(LAST_ERROR)) == error, "値が違えば待たずに TRUE");
        return;
    }
    __CPROVER_assert(park_waits == 1 && enter_address == seen && park_milliseconds == milliseconds && park_mark == 0, "同じなら渡した時間だけ一度待ち、値に触れない");
    __CPROVER_assert(got == (milliseconds == INFINITE || park_result ? TRUE : FALSE), "起こされれば TRUE");
    __CPROVER_assert(teb(FIELD(LAST_ERROR)) == (got ? error : ERROR_TIMEOUT), "時間切れだけが最後のエラーを変える");
}

/* 範囲: kernelbase.c の WakeByAddressSingle・WakeByAddressAll (CBMC)。任意の番地と最後のエラー。 */
/* cbmc::proof unwind(4) */
void kernelbase_address_wake(void) {
    UINT_PTR address = nondet_word();
    DWORD error = nondet_dword();
    BOOL all = nondet_int() ? TRUE : FALSE;
    set_teb(FIELD(LAST_ERROR), error);
    if (all) {
        WakeByAddressAll((void *)address);
    } else {
        WakeByAddressSingle((void *)address);
    }
    __CPROVER_assert(park_wakes == 1 && woken_address == (volatile UINT_PTR *)address && woken_how == (all ? PARK_ALL : PARK_ONE) && woken_mark == 0, "番地に触れずに一つか全てを起こす");
    __CPROVER_assert(teb(FIELD(LAST_ERROR)) == error, "最後のエラーは変えない");
}

/* 一貫した INIT_ONCE の語: 始めていないなら 0、初期化の途中なら待つスレッドの印だけ、非同期なら 3、終えたなら任意の文脈。 */
static UINT_PTR consistent_once(void) {
    UINT_PTR word = nondet_word();
    UINT_PTR phase = word & ONCE_STATE;
    __CPROVER_assume(phase == ONCE_DONE || word == phase || word == (ONCE_RUNNING | ONCE_WAITED));
    return word;
}

/* 範囲: kernelbase.c の InitOnceBeginInitialize (CBMC)。一貫した任意の語・任意の旗・最後のエラー。待つ間に始めたスレッドが終えるか失敗する。並行に動く他のスレッドの割り込みを除く。 */
/* cbmc::proof unwind(4) */
void kernelbase_once_begin(void) {
    volatile UINT_PTR once = consistent_once();
    UINT_PTR before = once;
    UINT_PTR phase = before & ONCE_STATE;
    DWORD flags = nondet_dword();
    DWORD error = nondet_dword();
    BOOL pending = 0x55;
    LPVOID context = (LPVOID)0xAAAAAAAAu;
    BOOL got;
    set_teb(FIELD(LAST_ERROR), error);
    /* 待つ間に、始めたスレッドが終える (失敗なら 0 に戻る)。 */
    park_word = &once;
    park_word_after = nondet_int() ? (nondet_word() & ~(UINT_PTR)ONCE_STATE) | ONCE_DONE : 0u;
    got = InitOnceBeginInitialize(&once, flags, &pending, nondet_int() ? &context : 0);
    if (flags > 2u) {
        __CPROVER_assert(!got && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER && once == before, "知らない旗と、確かめるだけと非同期の組は断る");
        return;
    }
    if (phase == ONCE_RUNNING && flags == 0) {
        __CPROVER_assert(park_waits == 1 && park_milliseconds == INFINITE && park_mark == 0 && enter_word == (ONCE_RUNNING | ONCE_WAITED), "待つスレッドの印を立て、他のスレッドの初期化を一度待つ");
        before = park_word_after;
        phase = before & ONCE_STATE;
    } else {
        __CPROVER_assert(park_waits == 0, "他は待たない");
    }
    if (phase == ONCE_DONE) {
        __CPROVER_assert(got && pending == FALSE && once == before, "終えていれば TRUE で、始めなくてよい");
        __CPROVER_assert(context == (LPVOID)0xAAAAAAAAu || (UINT_PTR)context == (before & ~(UINT_PTR)ONCE_STATE), "下の 2 ビットを除いた文脈");
    } else if (flags == INIT_ONCE_CHECK_ONLY) {
        __CPROVER_assert(!got && teb(FIELD(LAST_ERROR)) == ERROR_GEN_FAILURE && once == before, "確かめるだけなら、終えていなければ FALSE");
    } else if (phase == ONCE_FRESH) {
        __CPROVER_assert(got && pending == TRUE && once == (flags ? ONCE_ASYNC : ONCE_RUNNING), "呼んだスレッドが始める");
    } else if (phase == ONCE_ASYNC && flags == INIT_ONCE_ASYNC) {
        __CPROVER_assert(got && pending == TRUE && once == before, "非同期ならどのスレッドも始めてよい");
    } else {
        __CPROVER_assert(!got && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER && once == before, "同期と非同期は混ぜられない");
    }
    __CPROVER_assert(!got || teb(FIELD(LAST_ERROR)) == error, "成功なら最後のエラーを変えない");
    __CPROVER_assert(got || pending == 0x55, "失敗なら答えを書かない");
}

/* 範囲: kernelbase.c の InitOnceComplete (CBMC)。一貫した任意の語・任意の旗と文脈。 */
/* cbmc::proof unwind(4) */
void kernelbase_once_complete(void) {
    volatile UINT_PTR once = consistent_once();
    UINT_PTR before = once;
    UINT_PTR phase = before & ONCE_STATE;
    DWORD flags = nondet_dword();
    UINT_PTR context = nondet_word();
    BOOL failed = flags & INIT_ONCE_INIT_FAILED ? TRUE : FALSE;
    BOOL async = flags & INIT_ONCE_ASYNC ? TRUE : FALSE;
    BOOL got = InitOnceComplete(&once, flags, (LPVOID)context);
    if ((flags & ~6u) || flags == 6u || (context & ONCE_STATE) || (failed && context != 0)) {
        __CPROVER_assert(!got && once == before && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER, "知らない旗、非同期の失敗、下の 2 ビットの立つ文脈、失敗の文脈は断る");
    } else if (phase == ONCE_FRESH || phase == ONCE_DONE) {
        __CPROVER_assert(!got && once == before && teb(FIELD(LAST_ERROR)) == ERROR_GEN_FAILURE, "途中でなければ終えられない");
    } else if (async != (phase == ONCE_ASYNC ? TRUE : FALSE)) {
        __CPROVER_assert(!got && once == before && teb(FIELD(LAST_ERROR)) == ERROR_INVALID_PARAMETER, "始めたときと同じ種類で終える");
    } else {
        __CPROVER_assert(got && once == (failed ? 0u : context | ONCE_DONE), "失敗なら始めていない所へ戻り、他は文脈を置く");
        __CPROVER_assert(park_wakes == (before == (ONCE_RUNNING | ONCE_WAITED) ? 1 : 0), "待つスレッドがあれば起こす");
        __CPROVER_assert(park_wakes == 0 || (woken_address == &once && woken_how == PARK_ALL && woken_mark == 0), "全てを起こし、書いた語を変えない");
        return;
    }
    __CPROVER_assert(park_wakes == 0, "断れば起こさない");
}

/* 一度だけの初期化で呼ばれる関数。文脈を受け取らない呼び出しでは `context` は NULL。語を他の一貫した語へ変えることもある。 */
static int once_runs;
static BOOL once_wanted;
static BOOL once_answer;
static UINT_PTR once_context;
static BOOL once_meddles;
static UINT_PTR once_meddled;

static BOOL WINAPI initialize_once(volatile UINT_PTR *once, LPVOID parameter, LPVOID *context) {
    __CPROVER_assert((*once & ONCE_STATE) == ONCE_RUNNING && parameter == (LPVOID)0x77u && (context != 0) == once_wanted, "初期化の途中の語・渡した引数・渡した文脈の置き場で呼ぶ");
    once_runs++;
    if (context) {
        *context = (LPVOID)once_context;
    }
    if (once_meddles) {
        *once = once_meddled;
    }
    return once_answer;
}

/* 範囲: kernelbase.c の InitOnceExecuteOnce (CBMC)。他のスレッドの途中でない一貫した任意の語、関数の任意の答えと任意の文脈、文脈を受け取るか、関数が語を他の一貫した語へ変えるか。 */
/* cbmc::proof unwind(4) */
void kernelbase_once_execute(void) {
    volatile UINT_PTR once = consistent_once();
    UINT_PTR before = once;
    UINT_PTR word;
    LPVOID context = 0;
    BOOL wanted = nondet_int() ? TRUE : FALSE;
    BOOL got;
    /* 他のスレッドの途中を待つことは kernelbase_once_begin が確かめる。 */
    __CPROVER_assume((before & ONCE_STATE) != ONCE_RUNNING);
    once_wanted = wanted;
    once_answer = nondet_int();
    once_context = nondet_word();
    once_meddles = nondet_int() ? TRUE : FALSE;
    once_meddled = consistent_once();
    got = InitOnceExecuteOnce(&once, initialize_once, (LPVOID)0x77u, wanted ? &context : 0);
    word = wanted ? once_context : 0u;
    __CPROVER_assert(once_runs == (before == 0 ? 1 : 0), "始めていなければ一度だけ呼ぶ");
    __CPROVER_assert(failure_calls == 0 || (failure_offset == 3u && !got), "引数はスタックの語の最後のバイトで、戻れば FALSE");
    if ((before & ONCE_STATE) == ONCE_ASYNC) {
        __CPROVER_assert(failure_calls == 1 && failure_status == STATUS_INVALID_PARAMETER_2 && once == before, "非同期で始まっていればプロセスを終える");
    } else if (before != 0) {
        __CPROVER_assert(failure_calls == 0 && got && once == before && (!wanted || (UINT_PTR)context == (before & ~(UINT_PTR)ONCE_STATE)), "終えていれば覚えた文脈を渡す");
    } else if (once_answer && (word & ONCE_STATE)) {
        __CPROVER_assert(failure_calls == 1 && failure_status == STATUS_INVALID_PARAMETER_3, "文脈の下の 2 ビットが立てばプロセスを終える");
    } else if (once_meddles && (once_meddled & ONCE_STATE) == ONCE_ASYNC) {
        __CPROVER_assert(failure_calls == 1 && failure_status == STATUS_INVALID_PARAMETER_2, "関数が語を非同期に変えればプロセスを終える");
    } else if (once_meddles && (once_meddled & ONCE_STATE) != ONCE_RUNNING) {
        __CPROVER_assert(failure_calls == 1 && failure_status == STATUS_UNSUCCESSFUL, "関数が語を途中でなくせばプロセスを終える");
    } else if (once_answer) {
        __CPROVER_assert(failure_calls == 0 && got && once == (word | ONCE_DONE) && (!wanted || (UINT_PTR)context == once_context), "成功なら文脈を覚える");
    } else {
        __CPROVER_assert(failure_calls == 0 && !got && once == 0, "失敗なら始めていない所へ戻る");
    }
}
