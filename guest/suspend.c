#include "out.h"

/* SuspendThread・ResumeThread・GetThreadContext: 数・止めたスレッドのレジスタ・旗ごとに書く欄。 */

IMPORT DWORD WINAPI SuspendThread(HANDLE thread);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT BOOL WINAPI GetThreadContext(HANDLE thread, DWORD *context);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define WORDS 179u

static DWORD context[WORDS + 1];
static HANDLE gate;
static volatile DWORD turns, frame_address, waiting;
extern char spin_start[], spin_end[];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static BOOL ask(HANDLE thread, DWORD flags) {
    DWORD i;
    for (i = 0; i <= WORDS; i++) {
        context[i] = 0xCCCCCCCCu;
    }
    context[0] = flags;
    SetLastError(1234u);
    return GetThreadContext(thread, context);
}

/* 書かれた欄の範囲 (words の並び)。 */
static void ranges(void) {
    DWORD i, open = 0;
    put("  written=");
    for (i = 1; i <= WORDS + 1; i++) {
        DWORD touched = i <= WORDS && context[i] != 0xCCCCCCCCu;
        if (touched && !open) {
            put("[");
            put_hex(i * 4);
            open = 1;
        } else if (!touched && open) {
            put(",");
            put_hex(i * 4);
            put(")");
            open = 0;
        }
    }
    put("\r\n");
}

static DWORD WINAPI idle(LPVOID parameter) {
    turns = (DWORD)parameter;
    return 7;
}

static DWORD WINAPI waiter(LPVOID parameter) {
    DWORD here = 0;
    frame_address = (DWORD)&here;
    waiting = 1;
    WaitForSingleObject(gate, INFINITE);
    (void)parameter;
    return here;
}

__attribute__((naked)) static DWORD WINAPI spinner(LPVOID parameter) {
    __asm__ volatile("movl %esp, _frame_address\n"
                     "movl $0x11111111, %ebx\n"
                     "movl $0x22222222, %ecx\n"
                     "movl $0x33333333, %edx\n"
                     "movl $0x44444444, %esi\n"
                     "movl $0x55555555, %edi\n"
                     "movl $0x66666666, %ebp\n"
                     "movl $0x77777777, %eax\n"
                     "stc\n"
                     "_spin_start:\n"
                     "movl $1, _waiting\n"
                     "jmp _spin_start\n"
                     "_spin_end:\n");
}

static void fresh(void) {
    HANDLE thread = CreateThread(NULL, 0, idle, (LPVOID)0x1234, 4, NULL);
    static const DWORD flags[] = {0x10001, 0x10002, 0x10004, 0x10010, 0x10007, 0x10003, 0x10000, 0, 1, 7};
    DWORD i;
    SetLastError(1234u);
    result("suspend.fresh", SuspendThread(thread));
    result("suspend.again", SuspendThread(thread));
    result("resume.three", ResumeThread(thread));
    result("resume.two", ResumeThread(thread));
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        line("flags", flags[i]);
        result("  get", (DWORD)ask(thread, flags[i]));
        line("  kept", context[0]);
        ranges();
    }
    ask(thread, 0x10007);
    line("fresh.eax_start", context[44] == (DWORD)idle);
    line("fresh.ebx_parameter", context[41]);
    line("fresh.ecx", context[43]);
    line("fresh.edx", context[42]);
    line("fresh.esi", context[40]);
    line("fresh.edi", context[39]);
    line("fresh.ebp", context[45]);
    line("fresh.eflags", context[48]);
    line("fresh.cs", context[47]);
    line("fresh.ss", context[50]);
    line("fresh.ds", context[38]);
    line("fresh.es", context[37]);
    line("fresh.fs", context[36]);
    line("fresh.gs", context[35]);
    line("fresh.eip_outside", context[46] >= 0x70000000u);
    line("before", turns);
    result("resume.one", ResumeThread(thread));
    WaitForSingleObject(thread, INFINITE);
    line("after", turns);
    SetLastError(1234u);
    result("resume.ended", ResumeThread(thread));
    result("suspend.ended", SuspendThread(thread));
    result("context.ended", (DWORD)ask(thread, 0x10007));
    ranges();
    CloseHandle(thread);
}

static void most(void) {
    HANDLE thread = CreateThread(NULL, 0, idle, (LPVOID)5, 4, NULL);
    DWORD i, got = 0;
    for (i = 0; i < 126; i++) {
        got = SuspendThread(thread);
    }
    line("most.before", got);
    SetLastError(1234u);
    result("most.last", SuspendThread(thread));
    result("most.over", SuspendThread(thread));
    result("most.resume", ResumeThread(thread));
    while (ResumeThread(thread) > 1) {
    }
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

static void spinning(void) {
    HANDLE thread;
    waiting = 0;
    thread = CreateThread(NULL, 0, spinner, NULL, 0, NULL);
    while (!waiting) {
        Sleep(1);
    }
    SetLastError(1234u);
    result("spin.suspend", SuspendThread(thread));
    result("spin.context", (DWORD)ask(thread, 0x10007));
    line("  eax", context[44]);
    line("  ebx", context[41]);
    line("  ecx", context[43]);
    line("  edx", context[42]);
    line("  esi", context[40]);
    line("  edi", context[39]);
    line("  ebp", context[45]);
    line("  esp", context[49] == frame_address);
    line("  eip", context[46] >= (DWORD)spin_start && context[46] < (DWORD)spin_end);
    line("  carry", context[48] & 0xCD5u);
    waiting = 0;
    Sleep(30);
    line("  stopped", waiting);
    SetLastError(1234u);
    result("spin.resume", ResumeThread(thread));
    while (!waiting) {
        Sleep(1);
    }
    line("  goes", waiting);
    SuspendThread(thread);
    CloseHandle(thread);
}

static void blocked(void) {
    HANDLE thread;
    DWORD code = 0;
    waiting = 0;
    gate = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    while (!waiting) {
        Sleep(1);
    }
    Sleep(30);
    SetLastError(1234u);
    result("wait.suspend", SuspendThread(thread));
    result("wait.context", (DWORD)ask(thread, 0x10007));
    line("  esp_below", context[49] < frame_address);
    line("  esp_near", frame_address - context[49] < 0x400u);
    line("  eip_outside", context[46] >= 0x70000000u);
    SetEvent(gate);
    line("  held", WaitForSingleObject(thread, 50));
    SetLastError(1234u);
    result("wait.resume", ResumeThread(thread));
    line("  done", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("  code", code);
    CloseHandle(thread);
    CloseHandle(gate);
}

static DWORD WINAPI sleeper(LPVOID parameter) {
    HANDLE self = (HANDLE)parameter;
    DWORD got;
    waiting = 1;
    SetLastError(1234u);
    got = SuspendThread(self == NULL ? GetCurrentThread() : self);
    turns = GetLastError();
    waiting = 2;
    return got;
}

static void itself(void) {
    HANDLE thread;
    DWORD code = 0;
    waiting = 0;
    thread = CreateThread(NULL, 0, sleeper, NULL, 0, NULL);
    while (!waiting) {
        Sleep(1);
    }
    Sleep(30);
    line("itself.stopped", waiting);
    SetLastError(1234u);
    result("itself.resume", ResumeThread(thread));
    line("  done", WaitForSingleObject(thread, INFINITE));
    line("  after", waiting);
    line("  error", turns);
    GetExitCodeThread(thread, &code);
    line("  got", code);
    CloseHandle(thread);
}

static void floating(void) {
    HANDLE thread = CreateThread(NULL, 0, idle, (LPVOID)5, 4, NULL);
    static const DWORD flags[] = {0x10008, 0x10020, 0x1003F, 0x10040};
    DWORD i;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        line("flags", flags[i]);
        result("  get", (DWORD)ask(thread, flags[i]));
        line("  kept", context[0]);
        ranges();
    }
    ask(thread, 0x10028);
    for (i = 0; i < 8; i++) {
        line("  float", context[7 + i]);
    }
    line("  extended.control", context[51]);
    line("  extended.mxcsr", context[57]);
    ResumeThread(thread);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

/* 呼んだところのスタックポインタ。 */
__attribute__((naked)) static DWORD own_stack(void) {
    __asm__("movl %esp, %eax\n\tret");
}

static void others(void) {
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    SetLastError(1234u);
    result("null.suspend", SuspendThread(NULL));
    result("null.context", (DWORD)ask(NULL, 0x10007));
    SetLastError(1234u);
    result("event.suspend", SuspendThread(event));
    result("event.context", (DWORD)ask(event, 0x10007));
    SetLastError(1234u);
    result("self.context", (DWORD)ask(GetCurrentThread(), 0x10007));
    ranges();
    line("  esp_near", own_stack() - context[49] < 0x400u);
    line("  eip_outside", context[46] >= 0x70000000u);
    CloseHandle(event);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("suspend: start\r\n");
    fresh();
    most();
    spinning();
    blocked();
    itself();
    floating();
    others();
    put("suspend: end\r\n");
    ExitProcess(42);
}
