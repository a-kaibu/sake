/*
 * ファイバー (kernel32 の ConvertThreadToFiber・CreateFiber・SwitchToFiber・DeleteFiber など) の縦断シナリオ。
 *
 * - スレッドをファイバーにする・戻すときの答えと、スレッド環境のファイバーの欄。
 * - 切り替えの順、ファイバーごとに分かれるもの (スタックの範囲・例外の登録・FLS) と、スレッドに残るもの (最後のエラー・TLS)。
 * - x87 と SSE の制御の値を、FIBER_FLAG_FLOAT_SWITCH の有無で保つか。
 * - 消したファイバーの FLS の後始末、実行中のファイバーを消すかファイバーの関数が戻ったスレッドの終わり、別のスレッドへの引っ越し。
 */
#include "sehseen.h"

typedef void(WINAPI *FIBER_START)(LPVOID parameter);
typedef void(WINAPI *FLS_CALLBACK)(void *value);

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} BasicInfo;

IMPORT LPVOID WINAPI ConvertThreadToFiber(LPVOID parameter);
IMPORT LPVOID WINAPI ConvertThreadToFiberEx(LPVOID parameter, DWORD flags);
IMPORT BOOL WINAPI ConvertFiberToThread(void);
IMPORT LPVOID WINAPI CreateFiber(DWORD stack, FIBER_START start, LPVOID parameter);
IMPORT LPVOID WINAPI CreateFiberEx(DWORD commit, DWORD reserve, DWORD flags, FIBER_START start, LPVOID parameter);
IMPORT void WINAPI DeleteFiber(LPVOID fiber);
IMPORT void WINAPI SwitchToFiber(LPVOID fiber);
IMPORT BOOL WINAPI IsThreadAFiber(void);
IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT void *WINAPI FlsGetValue(DWORD index);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT BOOL WINAPI FlsFree(DWORD index);
IMPORT DWORD WINAPI TlsAlloc(void);
IMPORT LPVOID WINAPI TlsGetValue(DWORD index);
IMPORT BOOL WINAPI TlsSetValue(DWORD index, LPVOID value);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT DWORD WINAPI VirtualQuery(const void *address, BasicInfo *info, DWORD size);

#define MARK 0x1234u
#define FLOAT_SWITCH 1u

static LPVOID home;

static DWORD teb(DWORD offset) {
    DWORD value;
    __asm__ volatile("movl %%fs:(%1), %0" : "=r"(value) : "r"(offset));
    return value;
}

#define TEB_STACK_BASE 4u
#define TEB_STACK_LIMIT 8u
#define TEB_FIBER 0x10u

static void say(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static DWORD x87(void) {
    unsigned short control;
    __asm__ volatile("fnstcw %0" : "=m"(control));
    return control;
}

static void set_x87(DWORD value) {
    unsigned short control = (unsigned short)value;
    __asm__ volatile("fldcw %0" : : "m"(control));
}

static DWORD sse(void) {
    DWORD control;
    __asm__ volatile("stmxcsr %0" : "=m"(control));
    return control;
}

static void set_sse(DWORD value) {
    __asm__ volatile("ldmxcsr %0" : : "m"(value));
}

static void floats(const char *name) {
    put(name);
    put(" x87=");
    put_hex(x87());
    put(" sse=");
    put_hex(sse());
    put("\r\n");
}

static void set_floats(DWORD control, DWORD status) {
    set_x87(control);
    set_sse(status);
}

/* 今のスタックの範囲。確保の大きさは上の端から確保の先頭まで。 */
static void stack(const char *name) {
    BasicInfo info;
    DWORD here = (DWORD)&info;
    DWORD top = teb(TEB_STACK_BASE);
    VirtualQuery(&info, &info, sizeof info);
    put(name);
    put(" inside=");
    put_hex(here < top && here >= teb(TEB_STACK_LIMIT));
    put(" reserved=");
    put_hex(top - info.allocation);
    put("\r\n");
}

static void converting(void) {
    LPVOID again;
    line("thread.fiber_data", teb(TEB_FIBER));
    SetLastError(MARK);
    say("thread.is_fiber", (DWORD)IsThreadAFiber());
    say("thread.to_thread", (DWORD)ConvertFiberToThread());
    say("thread.convert.flags2", ConvertThreadToFiberEx(NULL, 2) != NULL);
    say("thread.convert.flags80000000", ConvertThreadToFiberEx(NULL, 0x80000000u) != NULL);
    home = ConvertThreadToFiber((LPVOID)0x5151u);
    say("convert", home != NULL);
    line("convert.current", teb(TEB_FIBER) == (DWORD)home);
    line("convert.data", *(DWORD *)home);
    say("convert.is_fiber", (DWORD)IsThreadAFiber());
    again = ConvertThreadToFiber((LPVOID)0x5252u);
    say("convert.again", again != NULL);
    line("convert.again.data", *(DWORD *)home);
    say("convert.back", (DWORD)ConvertFiberToThread());
    line("convert.back.fiber_data", teb(TEB_FIBER));
    say("convert.back.is_fiber", (DWORD)IsThreadAFiber());
    say("convert.back.again", (DWORD)ConvertFiberToThread());
    home = ConvertThreadToFiberEx((LPVOID)0x5353u, FLOAT_SWITCH);
    say("convert.float", home != NULL);
    ConvertFiberToThread();
    home = ConvertThreadToFiber((LPVOID)0x5454u);
}

static DWORD fls_index;
static DWORD tls_index;

static int __cdecl on_inside(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    line("inside.raise.code", record->code);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void fault(void) {
    *(volatile DWORD *)0 = 1;
}

static void WINAPI basic(LPVOID parameter) {
    Registration frame;
    void *value;
    DWORD error = GetLastError();
    line("inside.error", error);
    line("inside.parameter", (DWORD)parameter);
    line("inside.data", *(DWORD *)teb(TEB_FIBER));
    stack("inside.stack");
    SetLastError(MARK);
    say("inside.is_fiber", (DWORD)IsThreadAFiber());
    line("inside.tls", (DWORD)TlsGetValue(tls_index));
    SetLastError(MARK);
    value = FlsGetValue(fls_index);
    say("inside.fls", (DWORD)value);
    FlsSetValue(fls_index, (void *)0x2222u);
    line("inside.escaped", attempt(&frame, on_inside, fault));
    line("inside.head_after", head() != &frame);
    SetLastError(0x77);
    SwitchToFiber(home);
    line("inside.again.error", GetLastError());
    line("inside.again.fls", (DWORD)FlsGetValue(fls_index));
    SwitchToFiber(home);
    put("inside: not reached\r\n");
}

static DWORD cleanups;

static void WINAPI cleanup(void *value) {
    cleanups++;
    put("cleanup value=");
    put_hex((DWORD)value);
    put(" at_home=");
    put_hex(teb(TEB_FIBER) == (DWORD)home);
    put("\r\n");
}

static void switching(void) {
    LPVOID fiber;
    Registration *before = head();
    fls_index = FlsAlloc(cleanup);
    tls_index = TlsAlloc();
    FlsSetValue(fls_index, (void *)0x1111u);
    TlsSetValue(tls_index, (LPVOID)0x3333u);
    stack("home.stack");
    SetLastError(MARK);
    fiber = CreateFiber(0, basic, (LPVOID)0x6161u);
    say("create", fiber != NULL);
    line("create.data", *(DWORD *)fiber);
    line("create.current", teb(TEB_FIBER) == (DWORD)home);
    /* 引数は始まるときに読む。 */
    *(DWORD *)fiber = 0x6262u;
    SetLastError(0x66);
    SwitchToFiber(fiber);
    line("home.error", GetLastError());
    line("home.fls", (DWORD)FlsGetValue(fls_index));
    line("home.head_same", head() == before);
    line("home.current", teb(TEB_FIBER) == (DWORD)home);
    stack("home.stack.back");
    SetLastError(0x88);
    SwitchToFiber(fiber);
    /* 今のファイバーへの切り替え。 */
    SetLastError(MARK);
    SwitchToFiber(home);
    say("self", teb(TEB_FIBER) == (DWORD)home);
    DeleteFiber(fiber);
    say("delete", cleanups);
    line("delete.home_fls", (DWORD)FlsGetValue(fls_index));
}

/* 三つのファイバーが番号の値を持つときの FlsFree の後始末の順。 */
static void WINAPI hold(LPVOID parameter) {
    FlsSetValue(fls_index, parameter);
    SwitchToFiber(home);
}

static void freeing(void) {
    LPVOID a = CreateFiber(0, hold, (LPVOID)0xA1u);
    LPVOID b = CreateFiber(0, hold, (LPVOID)0xB2u);
    LPVOID c = CreateFiber(0, hold, (LPVOID)0xC3u);
    SwitchToFiber(b);
    SwitchToFiber(a);
    SwitchToFiber(c);
    SetLastError(MARK);
    say("fls.free", (DWORD)FlsFree(fls_index));
    DeleteFiber(a);
    DeleteFiber(b);
    DeleteFiber(c);
    say("fls.deleted", 0);
}

static void sized(const char *name, DWORD commit, DWORD reserve, DWORD flags);

static void WINAPI show_stack(LPVOID parameter) {
    stack((const char *)parameter);
    SwitchToFiber(home);
}

static void sized(const char *name, DWORD commit, DWORD reserve, DWORD flags) {
    LPVOID fiber;
    SetLastError(MARK);
    fiber = CreateFiberEx(commit, reserve, flags, show_stack, (LPVOID)name);
    say(name, fiber != NULL);
    if (fiber) {
        SwitchToFiber(fiber);
        DeleteFiber(fiber);
    }
}

static void sizes(void) {
    LPVOID fiber;
    sized("size.0.0", 0, 0, 0);
    sized("size.1000.20000", 0x1000, 0x20000, 0);
    sized("size.0.12345", 0, 0x12345, 0);
    sized("size.30000.20000", 0x30000, 0x20000, 0);
    sized("size.0.200000", 0, 0x200000, 0);
    sized("size.180000.0", 0x180000, 0, 0);
    sized("size.0.7fff0000", 0, 0x7FFF0000u, 0);
    sized("size.0.ffffffff", 0, 0xFFFFFFFFu, 0);
    sized("flags.2", 0, 0, 2);
    sized("flags.10000", 0, 0, 0x10000);
    SetLastError(MARK);
    fiber = CreateFiber(0x180000, show_stack, (LPVOID)"plain.180000");
    say("plain.180000", fiber != NULL);
    SwitchToFiber(fiber);
    DeleteFiber(fiber);
}

/* 制御の値。 */
static void WINAPI float_fiber(LPVOID parameter) {
    const char *name = parameter;
    put(name);
    floats(".start");
    set_floats(0x0C7Fu, 0x7F80u);
    SwitchToFiber(home);
    put(name);
    floats(".again");
    SwitchToFiber(home);
}

static void float_case(const char *name, DWORD home_flags, DWORD fiber_flags) {
    LPVOID fiber;
    ConvertFiberToThread();
    set_floats(0x027Fu, 0x1F80u);
    home = ConvertThreadToFiberEx(NULL, home_flags);
    set_floats(0x007Fu, 0x3F80u);
    fiber = CreateFiberEx(0, 0, fiber_flags, float_fiber, (LPVOID)name);
    SwitchToFiber(fiber);
    put(name);
    floats(".home");
    set_floats(0x047Fu, 0x5F80u);
    SwitchToFiber(fiber);
    put(name);
    floats(".home.again");
    DeleteFiber(fiber);
    set_floats(0x027Fu, 0x1F80u);
}

/* スレッドの終わり。 */
static void WINAPI returns(LPVOID parameter) {
    (void)parameter;
}

static void WINAPI deletes_itself(LPVOID parameter) {
    (void)parameter;
    DeleteFiber((LPVOID)teb(TEB_FIBER));
    put("deletes_itself: not reached\r\n");
}

static DWORD WINAPI enter_fiber(LPVOID start) {
    LPVOID fiber;
    ConvertThreadToFiber(NULL);
    fiber = CreateFiber(0, (FIBER_START)(DWORD)start, NULL);
    SwitchToFiber(fiber);
    put("enter_fiber: not reached\r\n");
    return 9;
}

static DWORD WINAPI deletes_home(LPVOID parameter) {
    LPVOID mine = ConvertThreadToFiber(NULL);
    (void)parameter;
    DeleteFiber(mine);
    put("deletes_home: not reached\r\n");
    return 9;
}

static DWORD WINAPI stays_fiber(LPVOID parameter) {
    (void)parameter;
    ConvertThreadToFiber(NULL);
    return 0x99;
}

static void ending(const char *name, THREAD_START start, LPVOID parameter) {
    HANDLE thread = CreateThread(NULL, 0, start, parameter, 0, NULL);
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

/* 別のスレッドで作って途中まで動かしたファイバーを、別のスレッドで続ける。 */
static DWORD traveller_thread;
static LPVOID traveller_home;

static void WINAPI travels(LPVOID parameter) {
    (void)parameter;
    traveller_thread = GetCurrentThreadId();
    FlsSetValue(fls_index, (void *)0x4444u);
    SwitchToFiber(traveller_home);
    line("travel.moved", traveller_thread != GetCurrentThreadId());
    line("travel.fls", (DWORD)FlsGetValue(fls_index));
    line("travel.tls", (DWORD)TlsGetValue(tls_index));
    SwitchToFiber(traveller_home);
}

static DWORD WINAPI carries(LPVOID fiber) {
    traveller_home = ConvertThreadToFiber(NULL);
    TlsSetValue(tls_index, (LPVOID)0x5555u);
    SwitchToFiber(fiber);
    ConvertFiberToThread();
    return 0x44;
}

static void travelling(void) {
    LPVOID fiber = CreateFiber(0, travels, NULL);
    fls_index = FlsAlloc(cleanup);
    traveller_home = home;
    SwitchToFiber(fiber);
    ending("travel", carries, fiber);
    DeleteFiber(fiber);
    FlsFree(fls_index);
}

/* ファイバーでないスレッドからの切り替えは、スレッド環境の欄の番地を触る。 */
static DWORD raised_code;
static DWORD raised_kind;
static DWORD raised_address;
static LPVOID target;

static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    raised_code = record->code;
    raised_kind = record->info[0];
    raised_address = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void switches(void) {
    SwitchToFiber(target);
}

static void raised(const char *name) {
    Registration frame;
    DWORD escaped = attempt(&frame, on_raise, switches);
    put(name);
    put(" escaped=");
    put_hex(escaped);
    put(" code=");
    put_hex(raised_code);
    put(" kind=");
    put_hex(raised_kind);
    put(" address=");
    put_hex(raised_address);
    put("\r\n");
}

/* 一度もファイバーにしていないスレッドからの切り替え。 */
static DWORD WINAPI never_fiber(LPVOID parameter) {
    raised((const char *)parameter);
    return 0x55;
}

/* 後に始めたスレッドが先に値を置いたときの、FlsFree の後始末の順。 */
static HANDLE first_set;
static HANDLE both_set;
static HANDLE finish;

static DWORD WINAPI sets_late(LPVOID parameter) {
    WaitForSingleObject(first_set, INFINITE);
    FlsSetValue(fls_index, parameter);
    SetEvent(both_set);
    WaitForSingleObject(finish, INFINITE);
    return 0;
}

static DWORD WINAPI sets_early(LPVOID parameter) {
    FlsSetValue(fls_index, parameter);
    SetEvent(first_set);
    WaitForSingleObject(finish, INFINITE);
    return 0;
}

static void thread_order(void) {
    HANDLE late, early;
    fls_index = FlsAlloc(cleanup);
    first_set = CreateEventA(NULL, TRUE, FALSE, NULL);
    both_set = CreateEventA(NULL, TRUE, FALSE, NULL);
    finish = CreateEventA(NULL, TRUE, FALSE, NULL);
    late = CreateThread(NULL, 0, sets_late, (LPVOID)0x7001u, 0, NULL);
    early = CreateThread(NULL, 0, sets_early, (LPVOID)0x7002u, 0, NULL);
    WaitForSingleObject(both_set, INFINITE);
    SetLastError(MARK);
    say("order.free", (DWORD)FlsFree(fls_index));
    SetEvent(finish);
    WaitForSingleObject(late, INFINITE);
    WaitForSingleObject(early, INFINITE);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fiber: start\r\n");
    converting();
    switching();
    freeing();
    sizes();
    float_case("float.none", 0, 0);
    float_case("float.fiber", 0, FLOAT_SWITCH);
    float_case("float.home", FLOAT_SWITCH, 0);
    float_case("float.both", FLOAT_SWITCH, FLOAT_SWITCH);
    ending("end.returns", enter_fiber, (LPVOID)returns);
    ending("end.deletes_itself", enter_fiber, (LPVOID)deletes_itself);
    ending("end.deletes_home", deletes_home, NULL);
    ending("end.stays_fiber", stays_fiber, NULL);
    travelling();
    target = CreateFiber(0, returns, NULL);
    ConvertFiberToThread();
    raised("thread.switch");
    ending("never", never_fiber, (LPVOID)"never.switch");
    thread_order();
    put("fiber: end\r\n");
    ExitProcess(42);
}
