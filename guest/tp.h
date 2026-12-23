/*
 * 新しい形のスレッドの置き場 (kernel32 の CreateThreadpoolWork・CreateThreadpoolTimer・CreateThreadpoolWait など) の
 * 縦断シナリオの共通部分: 宣言、環境 (TP_CALLBACK_ENVIRON)、答えを書く関数、例外を見て抜け出す呼び出し。
 */
#ifndef SAKE_GUEST_TP_H
#define SAKE_GUEST_TP_H

#include "sehseen.h"

typedef void(WINAPI *Finalizer)(HANDLE instance, LPVOID context);
typedef void(WINAPI *Canceller)(LPVOID context, LPVOID cleanup);
typedef void(WINAPI *Simple)(HANDLE instance, LPVOID context);
typedef void(WINAPI *Worker)(HANDLE instance, LPVOID context, HANDLE work);
typedef void(WINAPI *Waited)(HANDLE instance, LPVOID context, HANDLE wait, DWORD result);

typedef struct {
    DWORD words[6];
} CRITICAL_SECTION;

/* 環境。版 1 は priority の前までで、版 3 は全てを使う。 */
typedef struct {
    DWORD version;
    HANDLE pool;
    HANDLE group;
    Canceller cancel;
    LPVOID library;
    HANDLE activation;
    Finalizer finalize;
    /* 1 が長い関数、2 が残るスレッド。 */
    DWORD flags;
    /* 0 が高い、1 がふつう、2 が低い。 */
    DWORD priority;
    DWORD size;
} Environ;

IMPORT HANDLE WINAPI CreateThreadpool(LPVOID reserved);
IMPORT void WINAPI CloseThreadpool(HANDLE pool);
IMPORT void WINAPI SetThreadpoolThreadMaximum(HANDLE pool, DWORD most);
IMPORT BOOL WINAPI SetThreadpoolThreadMinimum(HANDLE pool, DWORD least);
IMPORT HANDLE WINAPI CreateThreadpoolCleanupGroup(void);
IMPORT void WINAPI CloseThreadpoolCleanupGroup(HANDLE group);
IMPORT void WINAPI CloseThreadpoolCleanupGroupMembers(HANDLE group, BOOL cancel, LPVOID context);
IMPORT BOOL WINAPI TrySubmitThreadpoolCallback(Simple function, LPVOID context, Environ *environ);
IMPORT HANDLE WINAPI CreateThreadpoolWork(Worker function, LPVOID context, Environ *environ);
IMPORT void WINAPI SubmitThreadpoolWork(HANDLE work);
IMPORT void WINAPI WaitForThreadpoolWorkCallbacks(HANDLE work, BOOL cancel);
IMPORT void WINAPI CloseThreadpoolWork(HANDLE work);
IMPORT HANDLE WINAPI CreateThreadpoolTimer(Worker function, LPVOID context, Environ *environ);
IMPORT void WINAPI SetThreadpoolTimer(HANDLE timer, long long *due, DWORD period, DWORD window);
IMPORT BOOL WINAPI SetThreadpoolTimerEx(HANDLE timer, long long *due, DWORD period, DWORD window);
IMPORT BOOL WINAPI IsThreadpoolTimerSet(HANDLE timer);
IMPORT void WINAPI WaitForThreadpoolTimerCallbacks(HANDLE timer, BOOL cancel);
IMPORT void WINAPI CloseThreadpoolTimer(HANDLE timer);
IMPORT HANDLE WINAPI CreateThreadpoolWait(Waited function, LPVOID context, Environ *environ);
IMPORT void WINAPI SetThreadpoolWait(HANDLE wait, HANDLE object, long long *due);
IMPORT BOOL WINAPI SetThreadpoolWaitEx(HANDLE wait, HANDLE object, long long *due, LPVOID reserved);
IMPORT void WINAPI WaitForThreadpoolWaitCallbacks(HANDLE wait, BOOL cancel);
IMPORT void WINAPI CloseThreadpoolWait(HANDLE wait);
IMPORT BOOL WINAPI CallbackMayRunLong(HANDLE instance);
IMPORT void WINAPI DisassociateCurrentThreadFromCallback(HANDLE instance);
IMPORT void WINAPI SetEventWhenCallbackReturns(HANDLE instance, HANDLE event);
IMPORT void WINAPI ReleaseSemaphoreWhenCallbackReturns(HANDLE instance, HANDLE semaphore, DWORD count);
IMPORT void WINAPI ReleaseMutexWhenCallbackReturns(HANDLE instance, HANDLE mutex);
IMPORT void WINAPI LeaveCriticalSectionWhenCallbackReturns(HANDLE instance, CRITICAL_SECTION *section);
IMPORT void WINAPI FreeLibraryWhenCallbackReturns(HANDLE instance, HANDLE library);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG most, LPCSTR name);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT HANDLE WINAPI OpenThread(DWORD access, BOOL inherit, DWORD id);
IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT BOOL WINAPI TryEnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);

#define MARK 0x1234u
#define SOON 5000u
#define QUIET 200u

static HANDLE done;
static HANDLE gate;
static HANDLE entered;
static volatile LONG count;

static inline void say(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static inline HANDLE event(BOOL manual) {
    return CreateEventA(NULL, manual, FALSE, NULL);
}

static inline DWORD waited(const char *name, HANDLE object, DWORD ms) {
    DWORD answer = WaitForSingleObject(object, ms);
    put(name);
    put(" waited=");
    put_hex(answer);
    put("\r\n");
    return answer;
}

static inline void start(void) {
    done = event(FALSE);
    gate = event(TRUE);
    entered = event(FALSE);
}

static inline Environ environ(void) {
    Environ made = {3u, NULL, NULL, NULL, NULL, NULL, NULL, 0, 1u, sizeof(Environ)};
    return made;
}

/* 最後に見た例外の引数。 */
static DWORD raised_info[5];

static inline int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    if (record->flags & 6u) {
        return CONTINUE_SEARCH;
    }
    line("  raised", record->code);
    line("  flags", record->flags);
    line("  params", record->params);
    for (DWORD i = 0; i < 5; i++) {
        raised_info[i] = record->info[i];
    }
    if (record->params) {
        line("  info", record->info[0]);
    }
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* `body` を呼び、例外が出れば番号を書いて抜け出す。 */
static inline void raising(const char *name, void (*body)(void)) {
    Registration frame;
    DWORD escaped;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    escaped = attempt(&frame, on_raise, body);
    line("  escaped", escaped);
    line("  error", GetLastError());
}

#endif
