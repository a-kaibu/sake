/*
 * 同期のファイル・パイプ・NUL へ OVERLAPPED を渡した読み書きと錠の、確かめる順と、失敗したときに残る値とイベント。
 */
#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI UnlockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI UnlockFileEx(HANDLE file, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);

#define SENTINEL 0x1234u
#define BAD ((void *)16)

static OVERLAPPED area;

/* 答え・数・最後のエラーを一行に書く。 */
static void told(const char *name, DWORD answer, DWORD count) {
    static const char DIGITS[] = "0123456789abcdef";
    DWORD values[3];
    char text[40];
    int at = 0;
    int i;
    int shift;
    values[2] = GetLastError();
    values[0] = answer;
    values[1] = count;
    for (i = 0; i < 3; i++) {
        BOOL begun = FALSE;
        text[at++] = i == 0 ? '=' : ' ';
        for (shift = 28; shift >= 0; shift -= 4) {
            DWORD digit = (values[i] >> shift) & 15u;
            if (digit != 0 || begun || shift == 0) {
                text[at++] = DIGITS[digit];
                begun = TRUE;
            }
        }
    }
    text[at] = 0;
    put(name);
    put(text);
    put("\r\n");
    SetLastError(SENTINEL);
}

static void reads(const char *name, HANDLE handle, void *into, DWORD len, OVERLAPPED *overlapped) {
    DWORD count = 0x77;
    BOOL answer;
    SetLastError(SENTINEL);
    answer = ReadFile(handle, into, len, &count, overlapped);
    told(name, (DWORD)answer, count);
}

static void writes(const char *name, HANDLE handle, const void *from, DWORD len, OVERLAPPED *overlapped) {
    DWORD count = 0x77;
    BOOL answer;
    SetLastError(SENTINEL);
    answer = WriteFile(handle, from, len, &count, overlapped);
    told(name, (DWORD)answer, count);
}

static void moves(const char *name, HANDLE handle, LONG distance, DWORD method) {
    DWORD at;
    SetLastError(SENTINEL);
    at = SetFilePointer(handle, distance, NULL, method);
    told(name, at, 0);
}

static OVERLAPPED *at(DWORD offset, DWORD high, HANDLE event) {
    area.internal = area.internal_high = 0x55;
    area.offset = offset;
    area.offset_high = high;
    area.event = event;
    return &area;
}

static void result(void) {
    told(" area", area.internal, area.internal_high);
}

static void locked(const char *name, HANDLE file, OVERLAPPED *overlapped, BOOL reading, void *buffer) {
    if (reading) {
        reads(name, file, buffer, 4, overlapped);
    } else {
        writes(name, file, buffer, 4, overlapped);
    }
    result();
    moves(" position", file, 0, 1);
}

static void files(void) {
    HANDLE one = CreateFileA("overlapedge.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE two = CreateFileA("overlapedge.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE only = CreateFileA("overlapedge.tmp", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL);
    HANDLE missing = (HANDLE)0x7770;
    char into[16];
    writes("file.write", one, "0123456789", 10, NULL);
    LockFile(one, 0, 0, 5, 0);
    locked("file.read.locked", two, at(2, 0, event), TRUE, into);
    told(" event", WaitForSingleObject(event, 0), 0);
    locked("file.write.locked", two, at(2, 0, event), FALSE, into);
    told(" event", WaitForSingleObject(event, 0), 0);
    locked("file.read.locked.badevent", two, at(2, 0, missing), TRUE, into);
    locked("file.write.locked.bad", two, at(2, 0, NULL), FALSE, BAD);
    UnlockFile(one, 0, 0, 5, 0);
    moves("file.begin", two, 3, 0);
    /* 位置 -1 (追記) と -2 (今の位置) の読み書き。 */
    locked("file.read.last", two, at(0xFFFFFFFFu, 0xFFFFFFFFu, NULL), TRUE, into);
    locked("file.read.now", two, at(0xFFFFFFFEu, 0xFFFFFFFFu, NULL), TRUE, into);
    locked("file.write.now", two, at(0xFFFFFFFEu, 0xFFFFFFFFu, NULL), FALSE, "wxyz");
    locked("file.read.third", two, at(0xFFFFFFFDu, 0xFFFFFFFFu, NULL), TRUE, into);
    locked("file.write.third", two, at(0xFFFFFFFDu, 0xFFFFFFFFu, NULL), FALSE, into);
    locked("file.write.highest", two, at(0xFFFFFFFFu, 0x7FFFFFFFu, NULL), FALSE, into);
    locked("file.read.highest", two, at(0xFFFFFFFFu, 0x7FFFFFFFu, NULL), TRUE, into);
    locked("file.read.negative.bad", two, at(0, 0x80000000u, NULL), TRUE, BAD);
    locked("file.write.negative.bad", two, at(0, 0x80000000u, NULL), FALSE, BAD);
    locked("file.read.negative.event", two, at(0, 0x80000000u, missing), TRUE, into);
    locked("file.read.bad.event", two, at(0, 0, missing), TRUE, BAD);
    locked("file.write.bad.event", two, at(0, 0, missing), FALSE, BAD);
    locked("file.write.denied.event", only, at(0, 0, missing), FALSE, into);
    locked("file.write.denied.bad", only, at(0, 0, NULL), FALSE, BAD);
    locked("file.write.denied.negative", only, at(0, 0x80000000u, NULL), FALSE, into);
    locked("file.read.notevent", two, at(0, 0, one), TRUE, into);
    CloseHandle(event);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    reads("file.read.none", two, into, 0, at(2, 0, event));
    result();
    told(" event", WaitForSingleObject(event, 0), 0);
    writes("file.write.none", two, into, 0, at(2, 0, event));
    result();
    told(" event", WaitForSingleObject(event, 0), 0);
    reads("event.read", event, into, 1, at(0, 0, NULL));
    result();
    CloseHandle(event);
    CloseHandle(only);
    CloseHandle(two);
    CloseHandle(one);
    DeleteFileA("overlapedge.tmp");
}


static HANDLE signaled;

static OVERLAPPED *evented(DWORD offset, DWORD high) {
    SetEvent(signaled);
    return at(offset, high, signaled);
}

/* 初めにシグナルでないイベント。 */
static OVERLAPPED *unset(DWORD offset) {
    ResetEvent(signaled);
    return at(offset, 0, signaled);
}

static void left(void) {
    result();
    told(" event", WaitForSingleObject(signaled, 0), 0);
}

static void orders(void) {
    HANDLE one = CreateFileA("overlapedge.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE two = CreateFileA("overlapedge.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE only = CreateFileA("overlapedge.tmp", GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE missing = (HANDLE)0x7770;
    char into[16];
    writes("order.write", one, "0123456789", 10, NULL);
    LockFile(one, 0, 0, 5, 0);
    moves("order.begin", two, 7, 0);
    writes("write.locked", two, into, 4, evented(2, 0));
    left();
    moves(" position", two, 0, 1);
    reads("read.locked", two, into, 4, evented(2, 0));
    left();
    moves(" position", two, 0, 1);
    reads("read.locked.now", two, into, 4, evented(0xFFFFFFFEu, 0xFFFFFFFFu));
    left();
    reads("read.none.locked", two, into, 0, evented(2, 0));
    left();
    writes("write.none.locked", two, into, 0, evented(2, 0));
    left();
    told("lock.refused", (DWORD)LockFileEx(two, 1, 0, 1, 0, evented(2, 0)), 0);
    left();
    told("lock.range", (DWORD)LockFileEx(two, 1, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, evented(300, 0)), 0);
    left();
    told("lock.badevent", (DWORD)LockFileEx(two, 1, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, at(300, 0, missing)), 0);
    result();
    told("lock.missing", (DWORD)LockFileEx(two, 1, 0, 1, 0, at(20, 0, missing)), 0);
    result();
    told("lock.missing.again", (DWORD)LockFileEx(one, 1, 0, 1, 0, at(20, 0, missing)), 0);
    result();
    told("lock.missing.undo", (DWORD)UnlockFileEx(two, 0, 1, 0, at(20, 0, NULL)), 0);
    result();
    told("lock.wrongevent", (DWORD)LockFileEx(two, 1, 0, 1, 0, at(20, 0, one)), 0);
    result();
    told("lock.wrongevent.undo", (DWORD)UnlockFileEx(two, 0, 1, 0, at(20, 0, NULL)), 0);
    result();
    told("lock.unset", (DWORD)LockFileEx(two, 1, 0, 1, 0, unset(20)), 0);
    left();
    told("lock.unset.shared", (DWORD)LockFileEx(one, 0, 0, 1, 0, unset(20)), 0);
    left();
    told("lock.unset.refused", (DWORD)LockFileEx(one, 3, 0, 1, 0, unset(20)), 0);
    left();
    told("lock.unset.range", (DWORD)LockFileEx(one, 1, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, unset(300)), 0);
    left();
    told("unlock.unset", (DWORD)UnlockFileEx(two, 0, 1, 0, unset(20)), 0);
    left();
    told("lock.unset.undo", (DWORD)UnlockFileEx(one, 0, 1, 0, unset(20)), 0);
    told("lock.missing.waits", (DWORD)LockFileEx(two, 2, 0, 1, 0, at(2, 0, missing)), 0);
    result();
    told("unlock.none", (DWORD)UnlockFileEx(two, 0, 1, 0, evented(300, 0)), 0);
    left();
    told("unlock.badevent", (DWORD)UnlockFileEx(one, 0, 5, 0, at(0, 0, missing)), 0);
    result();
    told("lock", (DWORD)LockFileEx(two, 1, 0, 1, 0, evented(2, 0)), 0);
    left();
    told("unlock", (DWORD)UnlockFileEx(two, 0, 1, 0, evented(2, 0)), 0);
    left();
    reads("read.negative", two, into, 4, evented(0, 0x80000000u));
    left();
    writes("write.negative", two, into, 4, evented(0, 0x80000000u));
    left();
    reads("read.bad", two, BAD, 4, evented(0, 0));
    left();
    writes("write.bad", two, BAD, 4, evented(0, 0));
    left();
    reads("read.highest", two, into, 4, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    writes("write.highest", two, into, 4, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("read.reach", two, into, 4, evented(0xFFFFFFFBu, 0x7FFFFFFFu));
    left();
    reads("read.end", two, into, 4, evented(10, 0));
    left();
    reads("read.none.negative", two, into, 0, evented(0, 0x80000000u));
    left();
    reads("read.none.last", two, into, 0, evented(0xFFFFFFFFu, 0xFFFFFFFFu));
    left();
    writes("write.none.last", two, into, 0, evented(0xFFFFFFFFu, 0xFFFFFFFFu));
    left();
    moves(" position", two, 0, 1);
    reads("read.none.missing", two, into, 0, at(0, 0, missing));
    result();
    reads("read.none.bad", two, BAD, 0, evented(0, 0));
    left();
    writes("write.none.bad", two, BAD, 0, evented(0, 0));
    left();
    reads("read.none.highest", two, into, 0, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("read.denied.bad", only, BAD, 4, evented(0, 0));
    left();
    reads("read.denied.event", only, into, 4, at(0, 0, missing));
    result();
    writes("read.missing", missing, BAD, 4, evented(0, 0));
    left();
    CloseHandle(only);
    CloseHandle(two);
    CloseHandle(one);
    DeleteFileA("overlapedge.tmp");
}

/* 別のスレッドの、OVERLAPPED つきの読み書き。 */
static struct {
    HANDLE pipe;
    HANDLE thread;
    DWORD len;
    DWORD count;
    DWORD error;
    BOOL reading;
    BOOL answer;
    char bytes[64];
} work;

static DWORD WINAPI worker(LPVOID unused) {
    (void)unused;
    SetLastError(SENTINEL);
    work.count = 0x77;
    work.answer = work.reading ? ReadFile(work.pipe, work.bytes, work.len, &work.count, &area)
                               : WriteFile(work.pipe, work.bytes, work.len, &work.count, &area);
    work.error = GetLastError();
    return 0;
}

static void begin(HANDLE pipe, BOOL reading, DWORD len) {
    work.pipe = pipe;
    work.reading = reading;
    work.len = len;
    evented(0, 0);
    work.thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
}

static void ended(const char *name) {
    if (WaitForSingleObject(work.thread, 150) != WAIT_OBJECT_0) {
        put(name);
        put("=waits\r\n");
    } else {
        SetLastError(work.error);
        told(name, (DWORD)work.answer, work.count);
        CloseHandle(work.thread);
    }
    left();
}

static void devices(HANDLE null) {
    HANDLE r;
    HANDLE w;
    char into[16];
    reads("null.read", null, into, 4, evented(0, 0));
    left();
    writes("null.write", null, "abcd", 4, evented(0, 0));
    left();
    reads("null.read.negative", null, into, 4, evented(0, 0x80000000u));
    left();
    writes("null.write.last", null, "abcd", 4, evented(0xFFFFFFFFu, 0xFFFFFFFFu));
    left();
    writes("null.write.highest", null, "abcd", 4, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("null.read.highest", null, into, 4, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("null.read.none", null, into, 0, evented(0, 0));
    left();
    CreatePipe(&r, &w, NULL, 16);
    writes("pipe.write.last", w, "abcdefgh", 8, evented(0xFFFFFFFFu, 0xFFFFFFFFu));
    left();
    writes("pipe.write.highest", w, "ij", 2, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("pipe.read.last", r, into, 1, evented(0xFFFFFFFFu, 0xFFFFFFFFu));
    left();
    reads("pipe.read.now", r, into, 1, evented(0xFFFFFFFEu, 0xFFFFFFFFu));
    left();
    reads("pipe.read.highest", r, into, 1, evented(0xFFFFFFFFu, 0x7FFFFFFFu));
    left();
    reads("pipe.read.none", r, into, 0, evented(0, 0));
    left();
    writes("pipe.write.none", w, into, 0, evented(0, 0));
    left();
    reads("pipe.read.all", r, into, 16, NULL);
    begin(r, TRUE, 4);
    ended("pipe.read.waiting");
    CloseHandle(w);
    ended("pipe.read.closed");
    CloseHandle(r);
    CreatePipe(&r, &w, NULL, 16);
    begin(w, FALSE, 40);
    ended("pipe.write.waiting");
    reads("pipe.read.part", r, into, 16, NULL);
    CloseHandle(r);
    ended("pipe.write.closed");
    CloseHandle(w);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    signaled = CreateEventA(NULL, TRUE, TRUE, NULL);
    files();
    orders();
    devices(GetStdHandle((DWORD)-10));
    ExitProcess(42);
}
