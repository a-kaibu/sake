/*
 * プロセスとスレッドの番号・優先度・時間・誤りの扱いの縦断シナリオ (kernel32 の GetProcessId・GetThreadId・GetPriorityClass・
 * SetPriorityClass・Get/SetProcessPriorityBoost・Get/SetThreadPriorityBoost・GetErrorMode・Get/SetThreadErrorMode・
 * GetProcessTimes・GetThreadTimes・GetSystemTimes・OpenThread・SwitchToThread・
 * SetThreadStackGuarantee・GetCurrentThreadStackLimits・SetThreadExecutionState)。
 *
 * - 番号: 擬似ハンドル・本物のハンドル・種類の違うハンドル・閉じたハンドル・NULL。
 * - 優先度の種類: 0x20・0x40・0x80・0x100・0x4000・0x8000・0・重ねたもの・背景の始まりと終わり、直した後の GetThreadPriority。
 * - 誤りの扱い: プロセスの分とスレッドの分、受け付ける旗の全てのビット。
 *
 * 番号そのものと時間の値は実行ごとに違うので、関係だけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef struct {
    DWORD low;
    DWORD high;
} TIMES;

IMPORT DWORD WINAPI GetProcessId(HANDLE process);
IMPORT DWORD WINAPI GetThreadId(HANDLE thread);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI OpenThread(DWORD access, BOOL inherit, DWORD id);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetPriorityClass(HANDLE process);
IMPORT BOOL WINAPI SetPriorityClass(HANDLE process, DWORD kind);
IMPORT int WINAPI GetThreadPriority(HANDLE thread);
IMPORT BOOL WINAPI SetThreadPriority(HANDLE thread, int priority);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT DWORD WINAPI SetThreadIdealProcessor(HANDLE thread, DWORD processor);
IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT BOOL WINAPI Process32First(HANDLE snapshot, DWORD *entry);
IMPORT BOOL WINAPI Process32Next(HANDLE snapshot, DWORD *entry);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT BOOL WINAPI GetProcessPriorityBoost(HANDLE process, BOOL *disabled);
IMPORT BOOL WINAPI SetProcessPriorityBoost(HANDLE process, BOOL disabled);
IMPORT BOOL WINAPI GetThreadPriorityBoost(HANDLE thread, BOOL *disabled);
IMPORT BOOL WINAPI SetThreadPriorityBoost(HANDLE thread, BOOL disabled);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);
IMPORT DWORD WINAPI GetErrorMode(void);
IMPORT DWORD WINAPI GetThreadErrorMode(void);
IMPORT BOOL WINAPI SetThreadErrorMode(DWORD mode, DWORD *old);
IMPORT BOOL WINAPI GetProcessTimes(HANDLE process, TIMES *created, TIMES *exited, TIMES *kernel, TIMES *user);
IMPORT BOOL WINAPI GetThreadTimes(HANDLE thread, TIMES *created, TIMES *exited, TIMES *kernel, TIMES *user);
IMPORT void WINAPI GetSystemTimePreciseAsFileTime(unsigned long long *time);
IMPORT BOOL WINAPI GetSystemTimes(TIMES *idle, TIMES *kernel, TIMES *user);
IMPORT BOOL WINAPI SetThreadStackGuarantee(DWORD *bytes);
IMPORT void WINAPI GetCurrentThreadStackLimits(DWORD *low, DWORD *high);
IMPORT DWORD WINAPI SetThreadExecutionState(DWORD flags);
IMPORT BOOL WINAPI SwitchToThread(void);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT DWORD WINAPI SuspendThread(HANDLE thread);
IMPORT BOOL WINAPI GetThreadContext(HANDLE thread, DWORD *context);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signaled, LPCSTR name);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put_value(label, result);
    put_value(" error", error);
}

static void newline(void) {
    put("\r\n");
}

static HANDLE event;
static HANDLE closed;

/* 番号を、自分のプロセス・自分のスレッド・他の値のどれかで書く。 */
static void show_id(const char *label, DWORD id) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put(id == 0 ? "0" : id == GetCurrentProcessId() ? "process" : id == GetCurrentThreadId() ? "thread" : "other");
    put_value(" error", error);
}

static void ids(void) {
    static const DWORD ACCESS[] = {0x400, 0x1000, 0x200, 0x40, 0x20, 0x800, 0x100000, 0x1F0FFF};
    TIMES spans[4];
    BOOL flag;
    DWORD code;
    HANDLE thread = OpenThread(0x40, FALSE, GetCurrentThreadId());
    HANDLE process = OpenProcess(0x400, FALSE, GetCurrentProcessId());
    DWORD i;
    put_value("ids opened thread", thread != NULL);
    put_value(" process", process != NULL);
    newline();
    SetLastError(MARK);
    show_id("ids process.pseudo", GetProcessId(GetCurrentProcess()));
    SetLastError(MARK);
    show_id(" real", GetProcessId(process));
    SetLastError(MARK);
    show_id(" event", GetProcessId(event));
    SetLastError(MARK);
    show_id(" thread", GetProcessId(thread));
    SetLastError(MARK);
    show_id(" pseudo_thread", GetProcessId(GetCurrentThread()));
    SetLastError(MARK);
    show_id(" null", GetProcessId(NULL));
    SetLastError(MARK);
    show_id(" closed", GetProcessId(closed));
    newline();
    SetLastError(MARK);
    show_id("ids thread.pseudo", GetThreadId(GetCurrentThread()));
    SetLastError(MARK);
    show_id(" real", GetThreadId(thread));
    SetLastError(MARK);
    show_id(" process", GetThreadId(process));
    SetLastError(MARK);
    show_id(" null", GetThreadId(NULL));
    newline();
    CloseHandle(thread);
    CloseHandle(process);
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        put_value("ids open_process access", ACCESS[i]);
        process = OpenProcess(ACCESS[i], FALSE, GetCurrentProcessId());
        SetLastError(MARK);
        show_id(" id", GetProcessId(process));
        SetLastError(MARK);
        answer(" class", GetPriorityClass(process) != 0);
        SetLastError(MARK);
        answer(" set", (DWORD)SetPriorityClass(process, 0x20));
        SetLastError(MARK);
        answer(" boost", (DWORD)GetProcessPriorityBoost(process, &flag));
        SetLastError(MARK);
        answer(" set", (DWORD)SetProcessPriorityBoost(process, FALSE));
        SetLastError(MARK);
        answer(" times", (DWORD)GetProcessTimes(process, &spans[0], &spans[1], &spans[2], &spans[3]));
        CloseHandle(process);
        newline();
    }
    /* 権限ごとに、開いたスレッドで番号を読めるか。 */
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        put_value("ids open_thread access", ACCESS[i]);
        SetLastError(MARK);
        thread = OpenThread(ACCESS[i], FALSE, GetCurrentThreadId());
        answer(" opened", thread != NULL);
        SetLastError(MARK);
        show_id(" id", GetThreadId(thread));
        SetLastError(MARK);
        answer(" priority", (DWORD)GetThreadPriority(thread));
        SetLastError(MARK);
        answer(" set", (DWORD)SetThreadPriority(thread, 0));
        SetLastError(MARK);
        answer(" boost", (DWORD)GetThreadPriorityBoost(thread, &flag));
        SetLastError(MARK);
        answer(" set", (DWORD)SetThreadPriorityBoost(thread, FALSE));
        SetLastError(MARK);
        answer(" times", (DWORD)GetThreadTimes(thread, &spans[0], &spans[1], &spans[2], &spans[3]));
        SetLastError(MARK);
        answer(" affinity", SetThreadAffinityMask(thread, 1) != 0);
        SetLastError(MARK);
        answer(" exit_code", (DWORD)GetExitCodeThread(thread, &code));
        SetLastError(MARK);
        answer(" wait", WaitForSingleObject(thread, 0));
        CloseHandle(thread);
        newline();
    }
    SetLastError(MARK);
    answer("ids open_thread zero", (DWORD)OpenThread(0x40, FALSE, 0));
    SetLastError(MARK);
    answer(" odd", (DWORD)OpenThread(0x40, FALSE, 0xFFFFFFF1u));
    newline();
}

static DWORD WINAPI idle(LPVOID argument) {
    (void)argument;
    return 0;
}

/* 背景の処理の始まり (0x100000) と終わり (0x200000) を、それぞれの種類から。 */
static void backgrounds(void) {
    static const DWORD KINDS[] = {0x20, 0x40, 0x80, 0x4000, 0x8000};
    static const DWORD STEPS[] = {0x200000, 0x100000, 0x100000, 0x300000, 0x100020, 0x200000, 0x200000};
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        SetPriorityClass(GetCurrentProcess(), KINDS[i]);
        put_value("background class", KINDS[i]);
        for (k = 0; k < sizeof STEPS / sizeof STEPS[0]; k++) {
            put_value(" step", STEPS[k]);
            SetLastError(MARK);
            answer(" result", (DWORD)SetPriorityClass(GetCurrentProcess(), STEPS[k]));
            put_value(" now", GetPriorityClass(GetCurrentProcess()));
            put_value(" thread", (DWORD)GetThreadPriority(GetCurrentThread()));
        }
        newline();
    }
}

/* プロセスの一覧の写しに見える、自分のプロセスの優先度 (pcPriClassBase)。 */
static DWORD base_priority(void) {
    static DWORD entry[74];
    DWORD found = 0;
    BOOL more;
    HANDLE snapshot = CreateToolhelp32Snapshot(2, 0);
    entry[0] = sizeof entry;
    for (more = Process32First(snapshot, entry); more; more = Process32Next(snapshot, entry)) {
        if (entry[2] == GetCurrentProcessId()) {
            found = entry[7];
        }
        entry[0] = sizeof entry;
    }
    CloseHandle(snapshot);
    return found;
}

/* 種類ごとの、一覧に見える優先度と、背景の処理を終えた後に戻る種類。 */
static void bases(void) {
    static const DWORD KINDS[] = {0x40, 0x4000, 0x20, 0x8000, 0x80};
    DWORD i;
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        SetPriorityClass(GetCurrentProcess(), KINDS[i]);
        put_value("base class", KINDS[i]);
        put_value(" base", base_priority());
        SetPriorityClass(GetCurrentProcess(), 0x100000);
        put_value(" begun", GetPriorityClass(GetCurrentProcess()));
        put_value(" base", base_priority());
        SetPriorityClass(GetCurrentProcess(), 0x200000);
        put_value(" ended", GetPriorityClass(GetCurrentProcess()));
        put_value(" base", base_priority());
        newline();
    }
    SetPriorityClass(GetCurrentProcess(), 0x20);
}

static void priorities(void) {
    static const DWORD KINDS[] = {0x20, 0x40, 0x80, 0x4000, 0x8000, 0, 1, 0x60, 0x10000020, 0x20,
                                  0xA0, 0xC0, 0x4020, 0x4040, 0x4080, 0x8020, 0x8080, 0xC000, 0x40000000, 0x20};
    DWORD i;
    BOOL flag;
    /* 始まりの種類は、起こしたプロセスから受け継ぐので書かない。 */
    SetLastError(MARK);
    answer("priority event", GetPriorityClass(event));
    SetLastError(MARK);
    answer(" null", GetPriorityClass(NULL));
    newline();
    SetPriorityClass(GetCurrentProcess(), 0x20);
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        put_value("priority set", KINDS[i]);
        SetLastError(MARK);
        answer(" result", (DWORD)SetPriorityClass(GetCurrentProcess(), KINDS[i]));
        put_value(" now", GetPriorityClass(GetCurrentProcess()));
        put_value(" thread", (DWORD)GetThreadPriority(GetCurrentThread()));
        newline();
    }
    backgrounds();
    bases();
    SetPriorityClass(GetCurrentProcess(), 0x100);
    put_value("priority realtime at_least_high", GetPriorityClass(GetCurrentProcess()) == 0x80 || GetPriorityClass(GetCurrentProcess()) == 0x100);
    newline();
    SetPriorityClass(GetCurrentProcess(), 0x20);
    SetLastError(MARK);
    answer("priority set_event", (DWORD)SetPriorityClass(event, 0x20));
    SetLastError(MARK);
    answer(" set_null", (DWORD)SetPriorityClass(NULL, 0x20));
    SetLastError(MARK);
    answer(" both_wrong", (DWORD)SetPriorityClass(NULL, 1));
    newline();
    for (i = 0; i < 4; i++) {
        BOOL wanted = i == 0 ? TRUE : i == 1 ? FALSE : i == 2 ? 2 : FALSE;
        flag = (BOOL)UNSET;
        put_value("boost set", (DWORD)wanted);
        SetLastError(MARK);
        answer(" process", (DWORD)SetProcessPriorityBoost(GetCurrentProcess(), wanted));
        SetLastError(MARK);
        answer(" get", (DWORD)GetProcessPriorityBoost(GetCurrentProcess(), &flag));
        put_value(" value", (DWORD)flag);
        flag = (BOOL)UNSET;
        SetLastError(MARK);
        answer(" get_thread", (DWORD)GetThreadPriorityBoost(GetCurrentThread(), &flag));
        put_value(" value", (DWORD)flag);
        SetLastError(MARK);
        answer(" thread", (DWORD)SetThreadPriorityBoost(GetCurrentThread(), wanted));
        flag = (BOOL)UNSET;
        SetLastError(MARK);
        answer(" get", (DWORD)GetThreadPriorityBoost(GetCurrentThread(), &flag));
        put_value(" value", (DWORD)flag);
        newline();
    }
    /* スレッドだけを変えたとき・プロセスを変えたときの、もう一方と、後から作ったスレッド。 */
    for (i = 0; i < 4; i++) {
        HANDLE thread;
        SetProcessPriorityBoost(GetCurrentProcess(), (BOOL)(i & 1));
        SetThreadPriorityBoost(GetCurrentThread(), (BOOL)(i >> 1));
        thread = CreateThread(NULL, 0, idle, NULL, 4, NULL);
        put_value("boost mixed", i);
        GetProcessPriorityBoost(GetCurrentProcess(), &flag);
        put_value(" process", (DWORD)flag);
        GetThreadPriorityBoost(GetCurrentThread(), &flag);
        put_value(" own", (DWORD)flag);
        GetThreadPriorityBoost(thread, &flag);
        put_value(" created", (DWORD)flag);
        ResumeThread(thread);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        GetThreadPriorityBoost(thread, &flag);
        put_value(" ended", (DWORD)flag);
        CloseHandle(thread);
        newline();
    }
    SetProcessPriorityBoost(GetCurrentProcess(), FALSE);
    SetThreadPriorityBoost(GetCurrentThread(), FALSE);
    flag = (BOOL)UNSET;
    SetLastError(MARK);
    answer("boost event", (DWORD)GetProcessPriorityBoost(event, &flag));
    put_value(" value", (DWORD)flag);
    SetLastError(MARK);
    answer(" thread_event", (DWORD)GetThreadPriorityBoost(event, &flag));
    put_value(" value", (DWORD)flag);
    newline();
}

static void error_modes(void) {
    static const DWORD PAIRS[] = {3, 0x8003, 0x8001, 7, 0x8007, 0x10003, 0x8002, 0};
    DWORD bit;
    DWORD old;
    /* プロセスの始まりの旗は、起こしたプロセスから受け継ぐので 0 にしてから始める。 */
    SetErrorMode(0);
    put_value("mode start", GetErrorMode());
    put_value(" thread", GetThreadErrorMode());
    newline();
    for (bit = 0; bit < 33; bit++) {
        DWORD mode = bit == 32 ? 0 : 1u << bit;
        DWORD previous = SetErrorMode(mode);
        put_value("mode bit", mode);
        put_value(" previous", previous);
        put_value(" now", GetErrorMode());
        old = UNSET;
        SetLastError(MARK);
        answer(" thread", (DWORD)SetThreadErrorMode(mode, &old));
        put_value(" old", old);
        put_value(" now", GetThreadErrorMode());
        put_value(" process", GetErrorMode());
        newline();
    }
    for (bit = 0; bit < sizeof PAIRS / sizeof PAIRS[0]; bit++) {
        old = UNSET;
        put_value("mode pair", PAIRS[bit]);
        SetLastError(MARK);
        answer(" thread", (DWORD)SetThreadErrorMode(PAIRS[bit], &old));
        put_value(" old", old);
        put_value(" now", GetThreadErrorMode());
        newline();
    }
    SetLastError(MARK);
    answer("mode null_old", (DWORD)SetThreadErrorMode(0, NULL));
    SetErrorMode(0);
    newline();
}

static BOOL zero(const TIMES *times) {
    return times->low == 0 && times->high == 0;
}

static void times(void) {
    TIMES created;
    TIMES exited;
    TIMES kernel;
    TIMES user;
    unsigned long long now;
    DWORD i;
    GetSystemTimeAsFileTime(&now);
    for (i = 0; i < 5; i++) {
        HANDLE handle = i == 0 ? GetCurrentProcess() : i == 1 ? GetCurrentThread() : i == 2 ? event : i == 3 ? NULL : closed;
        DWORD k;
        for (k = 0; k < 2; k++) {
            created.low = created.high = UNSET;
            exited = kernel = user = created;
            put_value("times handle", i);
            SetLastError(MARK);
            answer(k == 0 ? " process" : " thread", (DWORD)(k == 0 ? GetProcessTimes(handle, &created, &exited, &kernel, &user) : GetThreadTimes(handle, &created, &exited, &kernel, &user)));
            put_value(" created", created.high <= (DWORD)(now >> 32) && (DWORD)(now >> 32) - created.high <= 1);
            put_value(" exited_zero", zero(&exited));
            put_value(" kernel_high", kernel.high);
            put_value(" user_high", user.high);
            put_value(" untouched", created.low == UNSET && exited.low == UNSET && kernel.low == UNSET);
            newline();
        }
    }
    SetLastError(MARK);
    answer("times system", (DWORD)GetSystemTimes(&created, &kernel, &user));
    put_value(" idle_within_kernel", created.high < kernel.high || (created.high == kernel.high && created.low <= kernel.low));
    SetLastError(MARK);
    answer(" nulls", (DWORD)GetSystemTimes(NULL, NULL, NULL));
    newline();
}

static void stacks(void) {
    static const DWORD BYTES[] = {0, 1, 0x1000, 0x1001, 0x4000, 0x2000, 0, 0x7FFFFFFF};
    static const DWORD STATES[] = {0x80000000u, 0x80000001u, 0x80000002u, 0x80000003u, 0x80000040u, 0x80000041u, 1, 2, 0, 0x80000004u, 0x100, 0x80000000u, 0x40, 0x41, 0x42, 0x80000042u, 0x80000043u, 0x80000044u, 0x80000008u, 0x80000010u, 0x80000020u, 0x80000080u, 0xC0000000u, 0x80000000u};
    DWORD low;
    DWORD high;
    DWORD i;
    SetLastError(MARK);
    GetCurrentThreadStackLimits(&low, &high);
    put_value("stack within", (DWORD)&low > low && (DWORD)&low < high);
    put_value(" size", high - low);
    put_value(" low_part", low & 0xFFFF);
    put_value(" error", GetLastError());
    newline();
    for (i = 0; i < sizeof BYTES / sizeof BYTES[0]; i++) {
        DWORD bytes = BYTES[i];
        put_value("guarantee", bytes);
        SetLastError(MARK);
        answer(" result", (DWORD)SetThreadStackGuarantee(&bytes));
        put_value(" old", bytes);
        newline();
    }
    /* 1 ページずつ増やして、初めて断られる大きさ。 */
    for (i = 5; i <= 0x101; i++) {
        DWORD bytes = i * 0x1000u;
        SetLastError(MARK);
        if (!SetThreadStackGuarantee(&bytes)) {
            put_value("guarantee refused", i * 0x1000u);
            put_value(" error", GetLastError());
            put_value(" old", bytes);
            newline();
            break;
        }
    }
    for (i = 0; i < sizeof STATES / sizeof STATES[0]; i++) {
        put_value("execution", STATES[i]);
        SetLastError(MARK);
        answer(" previous", SetThreadExecutionState(STATES[i]));
        newline();
    }
    SetLastError(MARK);
    put_value("switch result_is_flag", (DWORD)SwitchToThread() <= 1);
    newline();
}

/* 権限ごとの、止める・レジスタを読む (止める権利のあるハンドルでは、自分を止めないので読むだけ)。 */
static void suspend_rights(void) {
    static const DWORD ACCESS[] = {0x2, 0x8, 0x48, 0x40, 0x800, 0x100000};
    static DWORD context[179];
    DWORD i;
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        HANDLE thread = OpenThread(ACCESS[i], FALSE, GetCurrentThreadId());
        put_value("suspend_rights access", ACCESS[i]);
        if (ACCESS[i] != 0x2) {
            SetLastError(MARK);
            answer(" suspend", SuspendThread(thread));
        }
        context[0] = 0x10002;
        SetLastError(MARK);
        answer(" context", (DWORD)GetThreadContext(thread, context));
        CloseHandle(thread);
        newline();
    }
}

/* 権限ごとの、止まりを解く・望みの CPU・割り当ての、断る順。 */
static void rights(void) {
    static const DWORD ACCESS[] = {0x2, 0x20, 0x40, 0x60, 0x400, 0x440, 0x800, 0x820, 0xC00, 0x100000, 0};
    DWORD i;
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        HANDLE thread;
        put_value("rights access", ACCESS[i]);
        SetLastError(MARK);
        thread = OpenThread(ACCESS[i], FALSE, GetCurrentThreadId());
        answer(" opened", thread != NULL);
        SetLastError(MARK);
        answer(" resume", ResumeThread(thread));
        SetLastError(MARK);
        answer(" ideal", SetThreadIdealProcessor(thread, 64) != 0xFFFFFFFFu);
        SetLastError(MARK);
        answer(" ideal_bad", SetThreadIdealProcessor(thread, 65) != 0xFFFFFFFFu);
        SetLastError(MARK);
        answer(" affinity", SetThreadAffinityMask(thread, 1) != 0);
        SetLastError(MARK);
        answer(" affinity_bad", SetThreadAffinityMask(thread, 0) != 0);
        SetLastError(MARK);
        answer(" priority_bad", (DWORD)SetThreadPriority(thread, 99));
        CloseHandle(thread);
        newline();
    }
    for (i = 0; i < 4; i++) {
        HANDLE thread;
        HANDLE process;
        put_value("rights id_plus", i);
        SetLastError(MARK);
        thread = OpenThread(0x40, FALSE, GetCurrentThreadId() + i);
        answer(" thread", thread != NULL);
        SetLastError(MARK);
        process = OpenProcess(0x400, FALSE, GetCurrentProcessId() + i);
        answer(" process", process != NULL);
        SetLastError(MARK);
        show_id(" same", GetThreadId(thread));
        CloseHandle(thread);
        CloseHandle(process);
        newline();
    }
}

static BOOL later(const TIMES *one, const TIMES *two) {
    return one->high > two->high || (one->high == two->high && one->low >= two->low);
}

/* 終わったスレッドの、番号と時間と、番号から開けるか。 */
static void ended(void) {
    TIMES created;
    TIMES exited;
    TIMES kernel;
    TIMES user;
    TIMES now;
    TIMES process;
    DWORD id;
    HANDLE thread = CreateThread(NULL, 0, idle, NULL, 4, &id);
    HANDLE again;
    GetThreadTimes(thread, &created, &exited, &kernel, &user);
    put_value("ended suspended exited_zero", zero(&exited));
    put_value(" used_zero", zero(&kernel) && zero(&user));
    ResumeThread(thread);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    SetLastError(MARK);
    answer(" times", (DWORD)GetThreadTimes(thread, &created, &exited, &kernel, &user));
    /* 終わった時刻は刻みより細かいので、同じ細かさの今と比べる。 */
    GetSystemTimePreciseAsFileTime((unsigned long long *)&now);
    put_value(" exited_after_created", later(&exited, &created));
    put_value(" now_after_exited", later(&now, &exited));
    GetProcessTimes(GetCurrentProcess(), &process, &exited, &kernel, &user);
    put_value(" thread_after_process", later(&created, &process));
    SetLastError(MARK);
    answer(" id", GetThreadId(thread) == id);
    SetLastError(MARK);
    again = OpenThread(0x40, FALSE, id);
    answer(" open_held", again != NULL);
    CloseHandle(again);
    CloseHandle(thread);
    SetLastError(MARK);
    answer(" open_closed", OpenThread(0x40, FALSE, id) != NULL);
    newline();
}

/* stacks でスタックの保証を上限まで増やしたスレッドは、ExitProcess の中の深い呼び出しであふれる (STATUS_STACK_OVERFLOW) ので、
 * 別のスレッドから終える。 */
static DWORD WINAPI leave(LPVOID argument) {
    (void)argument;
    ExitProcess(42);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("procthr: start\r\n");
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    closed = CreateEventA(NULL, TRUE, FALSE, NULL);
    CloseHandle(closed);
    ids();
    priorities();
    error_modes();
    times();
    stacks();
    rights();
    suspend_rights();
    ended();
    put("procthr: end\r\n");
    WaitForSingleObject(CreateThread(NULL, 0, leave, NULL, 0, NULL), 0xFFFFFFFFu);
    ExitProcess(41);
}
