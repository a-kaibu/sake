/*
 * kernel32 の TerminateThread。止まっている・走っている・イベントを待つスレッドと、終わったスレッド、自分自身を終わらせ、
 * 終了コード、持っていたミューテックスとクリティカルセクション、FLS の後始末の関数、スレッドでないハンドルを書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define CREATE_SUSPENDED 4u

typedef struct {
    DWORD debug;
    LONG lock;
    LONG recursion;
    DWORD owner;
    DWORD semaphore;
    DWORD spin;
} CRITICAL_SECTION;

IMPORT BOOL WINAPI TerminateThread(HANDLE thread, DWORD code);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT BOOL WINAPI TryEnterCriticalSection(CRITICAL_SECTION *section);
IMPORT DWORD WINAPI FlsAlloc(void(WINAPI *callback)(LPVOID value));
IMPORT BOOL WINAPI FlsSetValue(DWORD index, LPVOID value);

static HANDLE ready;
static HANDLE gate;
static HANDLE mutex;
static CRITICAL_SECTION section;
static volatile DWORD spins;
static volatile DWORD after;
static volatile DWORD cleaned;
static DWORD slot;

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void WINAPI clean(LPVOID value) {
    cleaned += (DWORD)value;
}

static DWORD WINAPI counting(LPVOID unused) {
    (void)unused;
    SetEvent(ready);
    for (;;) {
        spins++;
        Sleep(1);
    }
}

static DWORD WINAPI waiting(LPVOID unused) {
    (void)unused;
    SetEvent(ready);
    WaitForSingleObject(gate, INFINITE);
    after = 1;
    return 7;
}

static DWORD WINAPI holding(LPVOID unused) {
    (void)unused;
    FlsSetValue(slot, (LPVOID)1);
    WaitForSingleObject(mutex, INFINITE);
    EnterCriticalSection(&section);
    SetEvent(ready);
    Sleep(INFINITE);
    return 7;
}

static DWORD WINAPI itself(LPVOID pseudo) {
    FlsSetValue(slot, (LPVOID)0x100);
    TerminateThread(pseudo, 0x55);
    after = 2;
    return 7;
}

static DWORD WINAPI quick(LPVOID unused) {
    (void)unused;
    return 5;
}

/* 終わりを待って、待ちと終了コードの答えを書く。 */
static void ended(HANDLE thread) {
    DWORD code = 0;
    SetLastError(MARK);
    answer("  wait", WaitForSingleObject(thread, 5000));
    SetLastError(MARK);
    answer("  exit", (DWORD)GetExitCodeThread(thread, &code));
    line("  code", code);
}

static HANDLE started(DWORD(WINAPI *start)(LPVOID)) {
    HANDLE thread = CreateThread(NULL, 0, start, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    Sleep(20);
    return thread;
}

__declspec(noreturn) void entry(void) {
    HANDLE thread;
    DWORD seen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("termthread: start\r\n");
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    gate = CreateEventA(NULL, FALSE, FALSE, NULL);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    InitializeCriticalSection(&section);
    slot = FlsAlloc(clean);

    thread = CreateThread(NULL, 0, quick, NULL, CREATE_SUSPENDED, NULL);
    SetLastError(MARK);
    answer("suspended", (DWORD)TerminateThread(thread, 3));
    ended(thread);
    SetLastError(MARK);
    answer("  resume", ResumeThread(thread));
    CloseHandle(thread);

    thread = started(counting);
    SetLastError(MARK);
    answer("running", (DWORD)TerminateThread(thread, 4));
    ended(thread);
    seen = spins;
    Sleep(30);
    line("  stopped", spins == seen);
    CloseHandle(thread);

    thread = started(waiting);
    SetLastError(MARK);
    answer("waiting", (DWORD)TerminateThread(thread, 259));
    ended(thread);
    SetEvent(gate);
    Sleep(20);
    line("  after", after);
    SetLastError(MARK);
    answer("  gate", WaitForSingleObject(gate, 0));
    CloseHandle(thread);

    thread = started(holding);
    SetLastError(MARK);
    answer("holding", (DWORD)TerminateThread(thread, 6));
    ended(thread);
    line("  cleaned", cleaned);
    SetLastError(MARK);
    answer("  mutex", WaitForSingleObject(mutex, 0));
    SetLastError(MARK);
    answer("  release", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    answer("  try", (DWORD)TryEnterCriticalSection(&section));
    line("  owned", section.owner != 0);
    line("  recursion", section.recursion);
    CloseHandle(thread);

    thread = CreateThread(NULL, 0, itself, GetCurrentThread(), 0, NULL);
    put("itself\r\n");
    ended(thread);
    line("  after", after);
    line("  cleaned", cleaned);
    CloseHandle(thread);

    thread = CreateThread(NULL, 0, quick, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    SetLastError(MARK);
    answer("exited", (DWORD)TerminateThread(thread, 9));
    ended(thread);
    CloseHandle(thread);

    SetLastError(MARK);
    answer("closed", (DWORD)TerminateThread(thread, 9));
    SetLastError(MARK);
    answer("null", (DWORD)TerminateThread(NULL, 9));
    SetLastError(MARK);
    answer("event", (DWORD)TerminateThread(gate, 9));
    ExitProcess(42);
}
