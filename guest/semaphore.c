/*
 * セマフォの縦断シナリオ: SDL 1.2 の waveOut の音 (SDL_dibaudio.c) と同じに kernel32 を呼ぶ。
 *
 * - CreateSemaphoreA (始め 1、最大 2) と、数の尽きるまでの WaitForSingleObject (0 ミリ秒)。
 * - ReleaseSemaphore の前の数、最大を超える数、正でない数、セマフォでないハンドル。
 * - 正しくない始めと最大の数の CreateSemaphoreA。
 * - 音のスレッドと同じく、別のスレッドが GetCurrentThread の SetThreadPriority(THREAD_PRIORITY_HIGHEST)
 *   の後でセマフォを待ち、主のスレッドが Sleep の後で ReleaseSemaphore して起こす。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT BOOL WINAPI SetThreadPriority(HANDLE thread, int priority);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u
#define THREAD_PRIORITY_HIGHEST 2
#define FILL 0x5555u

static HANDLE semaphore;
static HANDLE woken;
/* 音のスレッドの待ちの結果 (起きた後は書かず、主のスレッドが終わるのを待ってから書く)。 */
static DWORD waited = FILL;

static void release(const char *name, HANDLE handle, LONG count) {
    LONG previous = (LONG)FILL;
    SetLastError(MARK);
    put(name);
    put("=");
    put_hex((DWORD)ReleaseSemaphore(handle, count, &previous));
    put(" previous=");
    put_hex((DWORD)previous);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void create(const char *name, LONG initial, LONG maximum) {
    HANDLE handle;
    SetLastError(MARK);
    handle = CreateSemaphoreA(NULL, initial, maximum, NULL);
    put(name);
    put("=");
    put_hex(handle != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (handle != NULL) {
        CloseHandle(handle);
    }
}

static DWORD WINAPI audio(LPVOID parameter) {
    (void)parameter;
    line("thread.pseudo", (DWORD)GetCurrentThread());
    line("thread.priority", (DWORD)SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST));
    waited = WaitForSingleObject(semaphore, INFINITE);
    SetEvent(woken);
    return 7;
}

void entry(void) {
    HANDLE event;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("semaphore: start\r\n");
    SetLastError(MARK);
    semaphore = CreateSemaphoreA(NULL, 1, 2, NULL);
    line("create", semaphore != NULL);
    line("create.error", GetLastError());
    line("wait.first", WaitForSingleObject(semaphore, 0));
    line("wait.empty", WaitForSingleObject(semaphore, 0));
    release("release", semaphore, 1);
    release("release.full", semaphore, 1);
    release("release.over", semaphore, 1);
    release("release.zero", semaphore, 0);
    release("release.negative", semaphore, -1);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    release("release.event", event, 1);
    line("wait.again", WaitForSingleObject(semaphore, 0));
    line("wait.last", WaitForSingleObject(semaphore, 0));
    line("wait.none", WaitForSingleObject(semaphore, 0));
    create("create.zero_max", 0, 0);
    create("create.over", 3, 2);
    create("create.negative", -1, 2);
    create("create.empty", 0, 1);
    SetLastError(MARK);
    line("priority.bad", (DWORD)SetThreadPriority(GetCurrentThread(), 5));
    line("priority.bad.error", GetLastError());
    SetLastError(MARK);
    line("priority.event", (DWORD)SetThreadPriority(event, 0));
    line("priority.event.error", GetLastError());

    woken = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, audio, NULL, 0, NULL);
    Sleep(50);
    line("woken.before", WaitForSingleObject(woken, 0));
    release("release.thread", semaphore, 1);
    line("woken", WaitForSingleObject(woken, INFINITE));
    line("joined", WaitForSingleObject(thread, INFINITE));
    line("thread.wait", waited);
    Sleep(0);
    line("close", (DWORD)CloseHandle(semaphore));
    CloseHandle(thread);
    CloseHandle(event);
    CloseHandle(woken);
    put("semaphore: exit\r\n");
    ExitProcess(42);
}
