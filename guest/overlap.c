/*
 * 同期に開いたファイルの OVERLAPPED つきの読み書きと、共有と排他の錠 (LockFileEx・UnlockFileEx)、その待ち。
 */
#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI UnlockFileEx(HANDLE file, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *count, BOOL wait);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI UnlockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);

#define SENTINEL 0x1234u
#define SHARE_ALL 7u
#define NOW 1u
#define EXCLUSIVE 2u

static OVERLAPPED area;
static char into[64];
static DWORD moved;

static OVERLAPPED *at(DWORD offset) {
    area.internal = area.internal_high = 0x55;
    area.offset = offset;
    area.offset_high = 0;
    area.event = NULL;
    return &area;
}

static void start(void) {
    int i;
    for (i = 0; i < 16; i++) {
        into[i] = '-';
    }
    into[16] = 0;
    moved = 0x77;
    SetLastError(SENTINEL);
}

/* 答え・最後のエラー・転送量・OVERLAPPED の四つの語・ファイルの位置。 */
static void told(const char *name, BOOL answer, HANDLE file) {
    DWORD error = GetLastError();
    put(name);
    line(".answer", (DWORD)answer);
    line(" error", error);
    line(" count", moved);
    line(" internal", area.internal);
    line(" high", area.internal_high);
    line(" offset", area.offset);
    line(" position", SetFilePointer(file, 0, NULL, 1));
}

static void transfers(void) {
    HANDLE file = CreateFileA("overlap.tmp", GENERIC_READ | GENERIC_WRITE, SHARE_ALL, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL);
    BOOL answer;
    start();
    answer = WriteFile(file, "0123456789", 10, &moved, at(0));
    told("write", answer, file);
    start();
    answer = WriteFile(file, "xyz", 3, &moved, at(4));
    told("write.middle", answer, file);
    start();
    answer = ReadFile(file, into, 4, &moved, at(3));
    told("read", answer, file);
    put(into);
    put("\r\n");
    start();
    answer = ReadFile(file, into, 8, &moved, at(6));
    told("read.short", answer, file);
    start();
    answer = ReadFile(file, into, 8, &moved, at(10));
    told("read.end", answer, file);
    start();
    answer = ReadFile(file, into, 8, &moved, at(100));
    told("read.beyond", answer, file);
    start();
    answer = ReadFile(file, into, 0, &moved, at(2));
    told("read.zero", answer, file);
    start();
    answer = ReadFile(file, into, 0, &moved, at(100));
    told("read.zero.beyond", answer, file);
    start();
    answer = WriteFile(file, "", 0, &moved, at(5));
    told("write.zero", answer, file);
    start();
    answer = WriteFile(file, "end", 3, &moved, at(20));
    told("write.beyond", answer, file);
    line("size", GetFileSize(file, NULL));
    start();
    answer = ReadFile(file, into, 8, NULL, at(8));
    told("read.nocount", answer, file);
    line(" gap", (DWORD)into[2]);
    start();
    answer = WriteFile(file, "q", 1, NULL, at(1));
    told("write.nocount", answer, file);
    start();
    at(0);
    area.offset = area.offset_high = 0xFFFFFFFFu;
    answer = WriteFile(file, "app", 3, &moved, &area);
    told("write.append", answer, file);
    line("size", GetFileSize(file, NULL));
    start();
    at(0);
    area.offset_high = 0x80000000u;
    answer = ReadFile(file, into, 3, &moved, &area);
    told("read.negative", answer, file);
    start();
    at(2);
    area.event = event;
    answer = ReadFile(file, into, 3, &moved, &area);
    told("read.event", answer, file);
    line(" set", WaitForSingleObject(event, 0));
    ResetEvent(event);
    start();
    at(2);
    area.event = event;
    answer = WriteFile(file, "ev", 2, &moved, &area);
    told("write.event", answer, file);
    line(" set", WaitForSingleObject(event, 0));
    ResetEvent(event);
    start();
    at(200);
    area.event = event;
    answer = ReadFile(file, into, 3, &moved, &area);
    told("read.event.end", answer, file);
    line(" set", WaitForSingleObject(event, 0));
    start();
    at(2);
    area.event = (HANDLE)0x7770;
    answer = ReadFile(file, into, 3, &moved, &area);
    told("read.badevent", answer, file);
    start();
    answer = ReadFile(file, (void *)16, 3, &moved, at(0));
    told("read.badbuffer", answer, file);
    start();
    answer = WriteFile(file, (void *)16, 3, &moved, at(0));
    told("write.badbuffer", answer, file);
    start();
    answer = ReadFile((HANDLE)0x7770, into, 3, &moved, at(0));
    told("read.badhandle", answer, file);
    start();
    at(3);
    ReadFile(file, into, 4, &moved, &area);
    moved = 0x77;
    SetLastError(SENTINEL);
    answer = GetOverlappedResult(file, &area, &moved, FALSE);
    told("result", answer, file);
    ReadFile(file, into, 4, &moved, at(300));
    moved = 0x77;
    SetLastError(SENTINEL);
    answer = GetOverlappedResult(file, &area, &moved, TRUE);
    told("result.end", answer, file);
    area.internal = 0x103;
    area.internal_high = 9;
    moved = 0x77;
    SetLastError(SENTINEL);
    answer = GetOverlappedResult(file, &area, &moved, FALSE);
    told("result.pending", answer, file);
    CloseHandle(event);
    CloseHandle(file);
    file = CreateFileA("overlap.tmp", GENERIC_READ, SHARE_ALL, NULL, OPEN_EXISTING, 0, NULL);
    start();
    answer = WriteFile(file, "no", 2, &moved, at(0));
    told("write.denied", answer, file);
    CloseHandle(file);
}

static HANDLE locker;
static OVERLAPPED wanted;
static DWORD wanted_flags;
static BOOL wanted_answer;
static DWORD wanted_error;

static DWORD WINAPI locking(LPVOID unused) {
    (void)unused;
    SetLastError(SENTINEL);
    wanted_answer = LockFileEx(locker, wanted_flags, 0, 8, 0, &wanted);
    wanted_error = GetLastError();
    return 0;
}

static HANDLE wants(HANDLE file, DWORD flags, HANDLE event) {
    locker = file;
    wanted_flags = flags;
    wanted.internal = wanted.internal_high = 0x55;
    wanted.offset = 4;
    wanted.offset_high = 0;
    wanted.event = event;
    return CreateThread(NULL, 0, locking, NULL, 0, NULL);
}

static BOOL ended(const char *name, HANDLE thread) {
    put(name);
    if (WaitForSingleObject(thread, 150) != WAIT_OBJECT_0) {
        put("=waits\r\n");
        line(" internal", wanted.internal);
        return FALSE;
    }
    line(".answer", (DWORD)wanted_answer);
    line(" error", wanted_error);
    line(" internal", wanted.internal);
    line(" high", wanted.internal_high);
    CloseHandle(thread);
    return TRUE;
}

static void lock(const char *name, HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *where) {
    BOOL answer;
    start();
    answer = LockFileEx(file, flags, reserved, low, high, where);
    line(name, (DWORD)answer);
    line(" error", GetLastError());
    line(" internal", where->internal);
    line(" high", where->internal_high);
}

static void unlock(const char *name, HANDLE file, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *where) {
    BOOL answer;
    start();
    answer = UnlockFileEx(file, reserved, low, high, where);
    line(name, (DWORD)answer);
    line(" error", GetLastError());
    line(" internal", where->internal);
    line(" high", where->internal_high);
}

static void locks(void) {
    HANDLE one = CreateFileA("overlap.tmp", GENERIC_READ | GENERIC_WRITE, SHARE_ALL, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE two = CreateFileA("overlap.tmp", GENERIC_READ | GENERIC_WRITE, SHARE_ALL, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL);
    HANDLE thread;
    lock("lock.reserved.null", NULL, NOW, 1, 1, 0, at(0));
    lock("lock.reserved.range", one, NOW, 1, 0xFFFFFFFFu, 0xFFFFFFFFu, at(300));
    lock("lock.range", one, NOW, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, at(300));
    lock("lock.null", NULL, NOW, 0, 1, 0, at(0));
    lock("lock.event", one, NOW | EXCLUSIVE, 0, 1, 0, at(400));
    unlock("unlock.reserved", one, 1, 1, 0, at(400));
    unlock("unlock.range", one, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, at(300));
    unlock("unlock.none", one, 0, 2, 0, at(400));
    unlock("unlock.other", two, 0, 1, 0, at(400));
    unlock("unlock", one, 0, 1, 0, at(400));
    unlock("unlock.null", NULL, 0, 1, 0, at(400));

    /* 排他の上に自分の共有を重ね、一つ外したときにどちらが残るか。 */
    lock("both.exclusive", one, NOW | EXCLUSIVE, 0, 8, 0, at(0));
    lock("both.shared", one, NOW, 0, 8, 0, at(0));
    lock("both.exclusive.again", one, NOW | EXCLUSIVE, 0, 8, 0, at(0));
    unlock("both.unlock", one, 0, 8, 0, at(0));
    lock("both.other", two, NOW, 0, 8, 0, at(0));
    unlock("both.unlock2", one, 0, 8, 0, at(0));
    unlock("both.unlock.other", two, 0, 8, 0, at(0));
    lock("own.shared", one, NOW, 0, 8, 0, at(0));
    lock("own.upgrade", one, NOW | EXCLUSIVE, 0, 8, 0, at(0));
    line("own.old", (DWORD)LockFile(two, 2, 0, 2, 0));
    line("own.old.unlock", (DWORD)UnlockFile(one, 0, 0, 8, 0));

    /* 待つ錠。 */
    lock("wait.hold", one, NOW | EXCLUSIVE, 0, 8, 0, at(0));
    thread = wants(two, EXCLUSIVE, event);
    ended("wait.exclusive", thread);
    line(" event", WaitForSingleObject(event, 0));
    unlock("wait.unlock", one, 0, 8, 0, at(0));
    ended("wait.woken", thread);
    line(" event", WaitForSingleObject(event, 0));
    unlock("wait.unlock2", two, 0, 8, 0, at(4));
    lock("wait.shared", one, NOW, 0, 8, 0, at(0));
    thread = wants(two, 0, NULL);
    if (!ended("wait.both.shared", thread)) {
        ExitProcess(1);
    }
    unlock("wait.unlock3", two, 0, 8, 0, at(4));
    thread = wants(two, EXCLUSIVE, NULL);
    ended("wait.closing", thread);
    lock("wait.passing", one, NOW, 0, 2, 0, at(9));
    unlock("wait.passing.unlock", one, 0, 2, 0, at(9));
    CloseHandle(one);
    ended("wait.closed", thread);
    CloseHandle(two);
    CloseHandle(event);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    transfers();
    locks();
    DeleteFileA("overlap.tmp");
    ExitProcess(42);
}
