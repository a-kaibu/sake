/*
 * ハンドルを写す縦断シナリオ (kernel32 の DuplicateHandle)。mono.dll はスレッドごとに GetCurrentThread() の擬似ハンドルを
 * 本物のハンドルに写し (DUPLICATE_SAME_ACCESS と、アクセス 0x1F03FF・継承つき・旗 0 の両方)、C の実行時は標準入出力の
 * ハンドルを継承つきで写す。
 *
 * - 行は、答え・最後のエラー・書いた値 (変わらなければ kept、0 なら zero、元と同じなら same、新しい値なら new)。
 * - 写したハンドルが同じものを指すことを、イベントを立てて待つ・ファイルの位置・スレッドの終わりで確かめる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from_process, HANDLE source, HANDLE to_process, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT BOOL WINAPI GetHandleInformation(HANDLE handle, DWORD *flags);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);

#define MARK 1234u
#define KEPT ((HANDLE)0x5A5A5A5Au)

static HANDLE copy(const char *name, HANDLE source, DWORD access, BOOL inherit, DWORD options) {
    HANDLE target = KEPT;
    DWORD error, flags = 99;
    BOOL result;
    SetLastError(MARK);
    result = DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &target, access, inherit, options);
    error = GetLastError();
    put("copy.");
    put(name);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(target == KEPT ? " kept" : target == NULL ? " zero" : target == source ? " same" : " new");
    if (result) {
        GetHandleInformation(target, &flags);
        put(" flags=");
        put_hex(flags);
    }
    put("\r\n");
    return target;
}

static HANDLE worker_self;
static HANDLE go;

static DWORD WINAPI worker(LPVOID ready) {
    worker_self = copy("worker", GetCurrentThread(), 0, FALSE, 2);
    SetEvent((HANDLE)ready);
    WaitForSingleObject(go, INFINITE);
    return 77;
}

void entry(void) {
    HANDLE self, event, twin, semaphore, mutex, file, thread, ready;
    DWORD code = 0, read;
    LONG previous = -1;
    char bytes[3] = {0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dupself: start\r\n");
    self = copy("thread", GetCurrentThread(), 0, FALSE, 2);
    line("self.wait", WaitForSingleObject(self, 0));
    line("self.close", (DWORD)CloseHandle(self));
    self = copy("thread.all", GetCurrentThread(), 0x1F03FFu, TRUE, 0);
    line("self.wait", WaitForSingleObject(self, 0));
    CloseHandle(self);
    self = copy("process", GetCurrentProcess(), 0, FALSE, 2);
    line("process.wait", WaitForSingleObject(self, 0));
    CloseHandle(self);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    twin = copy("event", event, 0, TRUE, 2);
    line("event.before", WaitForSingleObject(event, 0));
    SetEvent(twin);
    line("event.after", WaitForSingleObject(event, 0));
    CloseHandle(event);
    line("twin.alive", WaitForSingleObject(twin, 0));
    ResetEvent(twin);
    event = copy("event.close", twin, 0, FALSE, 3);
    SetLastError(MARK);
    line("closed.wait", WaitForSingleObject(twin, 0));
    line("closed.error", GetLastError());
    line("moved.wait", WaitForSingleObject(event, 0));
    twin = copy("event.sync_only", event, 0x100000u, FALSE, 0);
    SetLastError(MARK);
    line("sync_only.set", (DWORD)SetEvent(twin));
    line("sync_only.error", GetLastError());
    line("sync_only.wait", WaitForSingleObject(twin, 0));
    CloseHandle(twin);
    semaphore = CreateSemaphoreA(NULL, 0, 5, NULL);
    twin = copy("semaphore", semaphore, 0, FALSE, 2);
    ReleaseSemaphore(twin, 2, &previous);
    ReleaseSemaphore(semaphore, 1, &previous);
    line("semaphore.previous", (DWORD)previous);
    CloseHandle(twin);
    mutex = CreateMutexA(NULL, TRUE, NULL);
    twin = copy("mutex", mutex, 0, FALSE, 2);
    line("mutex.wait", WaitForSingleObject(twin, 0));
    CloseHandle(twin);
    DeleteFileA("dupself.tmp");
    file = CreateFileA("dupself.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_NEW, 0x80, NULL);
    WriteFile(file, "abcdef", 6, &read, NULL);
    CloseHandle(file);
    file = CreateFileA("dupself.tmp", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0x80, NULL);
    twin = copy("file", file, 0, TRUE, 2);
    ReadFile(file, &bytes[0], 1, &read, NULL);
    ReadFile(twin, &bytes[1], 1, &read, NULL);
    put("file.bytes=");
    put(bytes);
    put("\r\n");
    CloseHandle(file);
    ReadFile(twin, &bytes[0], 1, &read, NULL);
    put("file.after_close=");
    put(bytes);
    put("\r\n");
    CloseHandle(twin);
    DeleteFileA("dupself.tmp");
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, worker, ready, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    CloseHandle(thread);
    line("worker.running", WaitForSingleObject(worker_self, 0));
    GetExitCodeThread(worker_self, &code);
    line("worker.code", code);
    SetEvent(go);
    line("worker.wait", WaitForSingleObject(worker_self, INFINITE));
    GetExitCodeThread(worker_self, &code);
    line("worker.code", code);
    CloseHandle(worker_self);
    copy("null", NULL, 0, FALSE, 2);
    copy("closed", worker_self, 0, FALSE, 2);
    SetLastError(MARK);
    line("bad.process", (DWORD)DuplicateHandle(NULL, event, GetCurrentProcess(), &twin, 0, FALSE, 2));
    line("bad.process.error", GetLastError());
    SetLastError(MARK);
    line("no.target", (DWORD)DuplicateHandle(GetCurrentProcess(), event, GetCurrentProcess(), NULL, 0, FALSE, 2));
    line("no.target.error", GetLastError());
    line("event.still", WaitForSingleObject(event, 0));
    SetLastError(MARK);
    line("close_only", (DWORD)DuplicateHandle(GetCurrentProcess(), event, NULL, NULL, 0, FALSE, 1));
    line("close_only.error", GetLastError());
    SetLastError(MARK);
    line("close_only.wait", WaitForSingleObject(event, 0));
    put("dupself: exit\r\n");
    ExitProcess(42);
}
