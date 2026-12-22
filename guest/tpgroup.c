/*
 * 新しい形のスレッドの置き場の、まとめて片付ける組 (kernel32 の CreateThreadpoolCleanupGroup・
 * CloseThreadpoolCleanupGroupMembers・CloseThreadpoolCleanupGroup)、一度きりの仕事 (TrySubmitThreadpoolCallback)、動いて
 * いる関数の中から使う関数 (CallbackMayRunLong・DisassociateCurrentThreadFromCallback・SetEventWhenCallbackReturns など) の
 * 縦断シナリオ。
 *
 * 順は全てイベントで揃え、時刻とスレッドの番号は書かない。
 */
#include "tp.h"

static HANDLE pool;
static HANDLE semaphore;
static HANDLE mutex;
static CRITICAL_SECTION section;
static HANDLE library;
static DWORD mode;
static volatile DWORD kept[4];
static volatile LONG finalized;
static volatile LONG cancelled;
static LPVOID cancel_context[4];
static LPVOID cancel_cleanup[4];

static void WINAPI simple(HANDLE instance, LPVOID parameter) {
    kept[0] = (DWORD)parameter;
    kept[1] = instance != NULL;
    SetEvent(done);
}

static void WINAPI simple_blocks(HANDLE instance, LPVOID parameter) {
    (void)instance;
    (void)parameter;
    SetEvent(entered);
    WaitForSingleObject(gate, 4 * SOON);
    __sync_add_and_fetch(&count, 1);
}

static void WINAPI blocks(HANDLE instance, LPVOID parameter, HANDLE work) {
    (void)work;
    simple_blocks(instance, parameter);
}

static void WINAPI finalizes(HANDLE instance, LPVOID parameter) {
    kept[2] = (DWORD)parameter;
    kept[3] = instance != NULL;
    finalized++;
    SetEvent(done);
}

static void WINAPI cancels(LPVOID parameter, LPVOID cleanup) {
    if (cancelled < 4) {
        cancel_context[cancelled] = parameter;
        cancel_cleanup[cancelled] = cleanup;
    }
    cancelled++;
}

static void trying(void) {
    Environ given = environ();
    SetLastError(MARK);
    say("try", TrySubmitThreadpoolCallback(simple, (LPVOID)0x2222u, NULL));
    waited("try", done, SOON);
    line("try.context", kept[0]);
    line("try.instance", kept[1]);
    given.finalize = finalizes;
    kept[2] = 0;
    SetLastError(MARK);
    say("try.finalize", TrySubmitThreadpoolCallback(simple_blocks, (LPVOID)0x3333u, &given));
    waited("try.finalize", entered, SOON);
    line("try.finalize.before", (DWORD)finalized);
    SetEvent(gate);
    waited("try.finalize.after", done, SOON);
    line("try.finalize.context", kept[2]);
    line("try.finalize.instance", kept[3]);
    given = environ();
    given.version = 0;
    SetLastError(MARK);
    say("try.v0", TrySubmitThreadpoolCallback(simple, NULL, &given));
    waited("try.v0", done, SOON);
}

static void no_function(void) {
    TrySubmitThreadpoolCallback(NULL, NULL, NULL);
}

/* 組の一員を、動いている一つ・始まっていない一つ・頼んでいない一つにして片付ける。 */
static void clearing(const char *name, BOOL cancel) {
    Environ given = environ();
    HANDLE group;
    HANDLE running;
    HANDLE queued;
    DWORD i;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    group = CreateThreadpoolCleanupGroup();
    say("group", group != NULL);
    given.pool = pool;
    given.group = group;
    given.cancel = cancels;
    ResetEvent(gate);
    count = 0;
    cancelled = 0;
    running = CreateThreadpoolWork(blocks, (LPVOID)0xA1u, &given);
    SubmitThreadpoolWork(running);
    waited("group.running", entered, SOON);
    queued = CreateThreadpoolWork(blocks, (LPVOID)0xA2u, &given);
    SubmitThreadpoolWork(queued);
    SubmitThreadpoolWork(queued);
    CreateThreadpoolWork(blocks, (LPVOID)0xA3u, &given);
    say("group.try", TrySubmitThreadpoolCallback(simple_blocks, (LPVOID)0xA4u, &given));
    /* 動いている一つは、少し後で開く門で終わる。 */
    TrySubmitThreadpoolCallback((Simple)(void *)simple, (LPVOID)0x4444u, NULL);
    waited("group.beside", done, SOON);
    SetEvent(gate);
    SetLastError(MARK);
    CloseThreadpoolCleanupGroupMembers(group, cancel, (LPVOID)0xCCu);
    line("group.error", GetLastError());
    if (!cancel) {
        line("group.count", (DWORD)count);
    }
    line("group.cancelled", cancel ? cancelled <= 4 : (DWORD)cancelled);
    for (i = 0; i < 4 && !cancel; i++) {
        line("group.context", (DWORD)cancel_context[i]);
    }
    while (WaitForSingleObject(entered, 0) == 0) {
    }
    SetLastError(MARK);
    CloseThreadpoolCleanupGroup(group);
    line("group.close.error", GetLastError());
}

static DWORD WINAPI opens(LPVOID parameter) {
    (void)parameter;
    Sleep(QUIET);
    SetEvent(gate);
    return 0;
}

/* 門を閉じたまま取り消して片付ける: 始まっていないものだけに取り消しの関数が呼ばれ、動いているものは待つ。 */
static void cancelling(BOOL with_function) {
    Environ given = environ();
    HANDLE group = CreateThreadpoolCleanupGroup();
    HANDLE queued;
    HANDLE thread;
    DWORD i;
    DWORD id;
    given.pool = pool;
    given.group = group;
    given.cancel = with_function ? cancels : NULL;
    given.finalize = finalizes;
    finalized = 0;
    ResetEvent(gate);
    count = 0;
    cancelled = 0;
    for (i = 0; i < 4; i++) {
        cancel_context[i] = NULL;
        cancel_cleanup[i] = NULL;
    }
    queued = CreateThreadpoolWork(blocks, (LPVOID)0xB1u, &given);
    SubmitThreadpoolWork(queued);
    waited("cancel.running", entered, SOON);
    queued = CreateThreadpoolWork(blocks, (LPVOID)0xB2u, &given);
    SubmitThreadpoolWork(queued);
    SubmitThreadpoolWork(queued);
    CreateThreadpoolWork(blocks, (LPVOID)0xB3u, &given);
    TrySubmitThreadpoolCallback(simple_blocks, (LPVOID)0xB4u, &given);
    thread = CreateThread(NULL, 0, opens, NULL, 0, &id);
    SetLastError(MARK);
    CloseThreadpoolCleanupGroupMembers(group, TRUE, (LPVOID)0xCCu);
    line("cancel.error", GetLastError());
    line("cancel.count", (DWORD)count);
    line("cancel.calls", (DWORD)cancelled);
    line("cancel.finalized", (DWORD)finalized);
    for (i = 0; i < 4; i++) {
        line("cancel.context", (DWORD)cancel_context[i]);
        line("cancel.cleanup", (DWORD)cancel_cleanup[i]);
    }
    WaitForSingleObject(thread, SOON);
    CloseHandle(thread);
    WaitForSingleObject(done, 0);
    CloseThreadpoolCleanupGroupMembers(group, FALSE, NULL);
    CloseThreadpoolCleanupGroup(group);
}

static void WINAPI inside(HANDLE instance, LPVOID parameter, HANDLE work) {
    (void)parameter;
    (void)work;
    SetLastError(MARK);
    switch (mode) {
    case 0:
        kept[0] = (DWORD)CallbackMayRunLong(instance);
        kept[1] = GetLastError();
        SetLastError(MARK);
        kept[2] = (DWORD)CallbackMayRunLong(instance);
        kept[3] = GetLastError();
        return;
    case 1:
        SetEventWhenCallbackReturns(instance, done);
        ReleaseSemaphoreWhenCallbackReturns(instance, semaphore, 2);
        WaitForSingleObject(mutex, SOON);
        ReleaseMutexWhenCallbackReturns(instance, mutex);
        EnterCriticalSection(&section);
        LeaveCriticalSectionWhenCallbackReturns(instance, &section);
        FreeLibraryWhenCallbackReturns(instance, library);
        kept[0] = GetLastError();
        SetEvent(entered);
        WaitForSingleObject(gate, SOON);
        return;
    default:
        DisassociateCurrentThreadFromCallback(instance);
        kept[0] = GetLastError();
        SetEvent(entered);
        WaitForSingleObject(gate, SOON);
        SetEvent(done);
        return;
    }
}

static void instances(void) {
    Environ given = environ();
    HANDLE work = CreateThreadpoolWork(inside, NULL, NULL);
    HANDLE narrow;
    mode = 0;
    SubmitThreadpoolWork(work);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    line("long.first", kept[0]);
    line("long.first.error", kept[1]);
    line("long.second", kept[2]);
    line("long.second.error", kept[3]);
    given.pool = pool;
    narrow = CreateThreadpoolWork(inside, NULL, &given);
    SubmitThreadpoolWork(narrow);
    WaitForThreadpoolWorkCallbacks(narrow, FALSE);
    line("long.narrow", kept[0]);
    line("long.narrow.error", kept[1]);
    line("long.narrow.second", kept[2]);
    line("long.narrow.second.error", kept[3]);
    CloseThreadpoolWork(narrow);

    mode = 1;
    semaphore = CreateSemaphoreA(NULL, 0, 5, NULL);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    InitializeCriticalSection(&section);
    library = LoadLibraryA("winmm.dll");
    ResetEvent(gate);
    SubmitThreadpoolWork(work);
    waited("returns.entered", entered, SOON);
    line("returns.error", kept[0]);
    waited("returns.event.before", done, 0);
    waited("returns.semaphore.before", semaphore, 0);
    waited("returns.mutex.before", mutex, 0);
    line("returns.section.before", (DWORD)TryEnterCriticalSection(&section));
    SetEvent(gate);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    waited("returns.event", done, SOON);
    waited("returns.semaphore.1", semaphore, SOON);
    waited("returns.semaphore.2", semaphore, SOON);
    waited("returns.semaphore.3", semaphore, 0);
    waited("returns.mutex", mutex, SOON);
    EnterCriticalSection(&section);
    LeaveCriticalSection(&section);
    put("returns.section\r\n");

    /* 切り離した関数は、動いていても待たれない。 */
    mode = 2;
    ResetEvent(gate);
    SubmitThreadpoolWork(work);
    waited("apart.entered", entered, SOON);
    line("apart.error", kept[0]);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    waited("apart.waited", done, 0);
    SetEvent(gate);
    waited("apart.done", done, SOON);
    CloseThreadpoolWork(work);
}

static void null_group(void) {
    CloseThreadpoolCleanupGroup(NULL);
}

static void null_members(void) {
    CloseThreadpoolCleanupGroupMembers(NULL, FALSE, NULL);
}

static void null_long(void) {
    say("  null.long", CallbackMayRunLong(NULL));
}

static void null_event(void) {
    SetEventWhenCallbackReturns(NULL, done);
}

static void null_apart(void) {
    DisassociateCurrentThreadFromCallback(NULL);
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start();
    trying();
    pool = CreateThreadpool(NULL);
    SetThreadpoolThreadMaximum(pool, 1);
    clearing("members.wait", FALSE);
    clearing("members.cancel", TRUE);
    put("cancel.function\r\n");
    cancelling(TRUE);
    put("cancel.quiet\r\n");
    cancelling(FALSE);
    instances();
    raising("try.no_function", no_function);
    raising("null.group", null_group);
    raising("null.members", null_members);
    raising("null.long", null_long);
    raising("null.event", null_event);
    raising("null.apart", null_apart);
    ExitProcess(0);
}
