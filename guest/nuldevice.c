/*
 * 標準入力の NUL と、パイプの位置・閉じ方・OVERLAPPED。NUL は中身の無いファイルのように読め、書いたものは消える。パイプの読む端を
 * 閉じると、前の書き込みを捨てて置き場が空いた分だけ、待っている書き込みが成功して済む。
 */
#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);
IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI UnlockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);
IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *position, DWORD method);
IMPORT BOOL WINAPI SetStdHandle(DWORD which, HANDLE handle);

#define SENTINEL 0x1234u
#define BAD ((void *)16)

static char bytes[8192];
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

/* 端のハンドルの位置。 */
static void positions(const char *name, HANDLE handle) {
    put(name);
    put("\r\n");
    moves(" begin", handle, 5, 0);
    moves(" current", handle, 0, 1);
    moves(" forward", handle, 2, 1);
    moves(" before", handle, -100, 1);
    moves(" current", handle, 0, 1);
    moves(" end", handle, 0, 2);
    moves(" end.next", handle, 3, 2);
    moves(" current", handle, 0, 1);
    moves(" method", handle, 0, 9);
}

static void null_device(HANDLE null) {
    LONGLONG size = 0x77;
    char into[8];
    positions("null", null);
    reads("null.read", null, into, 4, NULL);
    moves("null.current", null, 0, 1);
    writes("null.write", null, "abcd", 4, NULL);
    moves("null.current", null, 0, 1);
    reads("null.read.bad", null, BAD, 4, NULL);
    writes("null.write.bad", null, BAD, 4, NULL);
    reads("null.read.none", null, BAD, 0, NULL);
    writes("null.write.none", null, BAD, 0, NULL);
    reads("null.read.at", null, into, 4, at(3, 0, NULL));
    result();
    writes("null.write.at", null, "abcd", 4, at(3, 0, NULL));
    result();
    moves("null.current", null, 0, 1);
    SetLastError(SENTINEL);
    told("null.size", GetFileSize(null, NULL), 0);
    told("null.sizeex", (DWORD)GetFileSizeEx(null, &size), (DWORD)size);
    told("null.seekex", (DWORD)SetFilePointerEx(null, 0x100000002, &size, 0), (DWORD)size);
    told("null.lock", (DWORD)LockFile(null, 0, 0, 1, 0), 0);
    told("null.unlock", (DWORD)UnlockFile(null, 0, 0, 1, 0), 0);
    told("null.lockex", (DWORD)LockFileEx(null, 1, 0, 1, 0, at(0, 0, NULL)), 0);
    result();
    told("null.end", (DWORD)SetEndOfFile(null), 0);
    told("null.flush", (DWORD)FlushFileBuffers(null), 0);
    told("null.wait", WaitForSingleObject(null, 0), 0);
    told("null.close", (DWORD)CloseHandle(null), 0);
    told("null.closed", (DWORD)CloseHandle(null), 0);
}

typedef struct {
    HANDLE pipe;
    HANDLE thread;
    DWORD len;
    DWORD count;
    DWORD error;
    BOOL answer;
    int kind;
} Work;
static Work works[4];

static DWORD WINAPI worker(LPVOID which) {
    Work *work = (Work *)which;
    SetLastError(SENTINEL);
    work->count = 0x77;
    if (work->kind == 0) {
        work->answer = WriteFile(work->pipe, bytes, work->len, &work->count, NULL);
    } else {
        work->answer = FlushFileBuffers(work->pipe);
    }
    work->error = GetLastError();
    return 0;
}

static void begin(int which, HANDLE pipe, int kind, DWORD len) {
    works[which].pipe = pipe;
    works[which].kind = kind;
    works[which].len = len;
    works[which].thread = CreateThread(NULL, 0, worker, &works[which], 0, NULL);
}

static BOOL ended(const char *name, int which) {
    if (WaitForSingleObject(works[which].thread, 150) != WAIT_OBJECT_0) {
        put(name);
        put("=waits\r\n");
        return FALSE;
    }
    SetLastError(works[which].error);
    told(name, (DWORD)works[which].answer, works[which].count);
    CloseHandle(works[which].thread);
    return TRUE;
}

static void available(const char *name, HANDLE pipe) {
    DWORD held = 0x77;
    BOOL answer;
    SetLastError(SENTINEL);
    answer = PeekNamedPipe(pipe, NULL, 0, NULL, &held, NULL);
    told(name, (DWORD)answer, held);
}

/* 読む端を閉じたとき、待っている書き込みの答えは、その前に残る書き込みがあるかで決まる。 */
static void closing(const char *name, DWORD first, DWORD second) {
    HANDLE r;
    HANDLE w;
    CreatePipe(&r, &w, NULL, 16);
    put(name);
    put("\r\n");
    if (first != 0) {
        writes(" first", w, bytes, first, NULL);
    }
    begin(0, w, 0, second);
    ended(" second", 0);
    available(" held", r);
    CloseHandle(r);
    ended(" closed", 0);
    writes(" after", w, bytes, 1, NULL);
    CloseHandle(w);
}

static void pipes(void) {
    HANDLE r;
    HANDLE w;
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    char into[16];
    CreatePipe(&r, &w, NULL, 16);
    writes("pipe.write", w, "0123456789", 10, NULL);
    positions("pipe.reader", r);
    positions("pipe.writer", w);
    reads("pipe.read", r, into, 4, NULL);
    moves("pipe.current", r, 0, 1);
    writes("pipe.write", w, "ab", 2, NULL);
    moves("pipe.current", w, 0, 1);
    reads("pipe.read.at", r, into, 3, at(1, 0, event));
    result();
    told("pipe.event", WaitForSingleObject(event, 0), (DWORD)(unsigned char)into[0]);
    moves("pipe.current", r, 0, 1);
    writes("pipe.write.at", w, "cd", 2, at(1, 0, event));
    result();
    moves("pipe.current", w, 0, 1);
    available("pipe.held", r);
    reads("pipe.read.negative", r, into, 1, at(0, 0x80000000u, NULL));
    result();
    writes("pipe.write.badevent", w, "cd", 2, at(0, 0, (HANDLE)0x7770));
    result();
    begin(1, w, 1, 0);
    ended("pipe.flush", 1);
    begin(0, w, 0, 1);
    ended("pipe.write.flushing", 0);
    reads("pipe.read.flushing", r, into, 4, NULL);
    ended("pipe.flush.part", 1);
    reads("pipe.read.all", r, into, 16, NULL);
    ended("pipe.flushed", 1);
    ended("pipe.write.flushed", 0);
    available("pipe.held", r);
    writes("pipe.write.bad", w, BAD, 0, NULL);
    reads("pipe.read.bad", r, BAD, 1, NULL);
    reads("pipe.read.rest", r, into, 16, NULL);
    CloseHandle(w);
    reads("pipe.ended.bad", r, BAD, 1, NULL);
    reads("pipe.ended.at", r, into, 1, at(0, 0, event));
    result();
    told("pipe.ended.event", WaitForSingleObject(event, 0), 0);
    available("pipe.ended.held", r);
    told("pipe.ended.size", GetFileSize(r, NULL), 0);
    CloseHandle(r);
    CreatePipe(&r, &w, NULL, 16);
    CloseHandle(r);
    writes("pipe.noreader.bad", w, BAD, 1, NULL);
    writes("pipe.noreader.at", w, "a", 1, at(0, 0, event));
    result();
    told("pipe.noreader.size", GetFileSize(w, NULL), 0);
    told("pipe.noreader.wait", WaitForSingleObject(w, 0), 0);
    CloseHandle(w);
    CreatePipe(&r, &w, NULL, 16);
    writes("flush.closing", w, "abc", 3, NULL);
    begin(1, w, 1, 0);
    ended("flush.waiting", 1);
    CloseHandle(r);
    ended("flush.closed", 1);
    CloseHandle(w);
    CloseHandle(event);
    closing("closing 0 40", 0, 40);
    closing("closing 0 17", 0, 17);
    closing("closing 1 16", 1, 16);
    closing("closing 1 17", 1, 17);
    closing("closing 10 10", 10, 10);
    closing("closing 16 1", 16, 1);
    closing("closing 16 40", 16, 40);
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
    HANDLE one = CreateFileA("nuldevice.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE two = CreateFileA("nuldevice.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE only = CreateFileA("nuldevice.tmp", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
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
    DeleteFileA("nuldevice.tmp");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    null_device(GetStdHandle((DWORD)-10));
    pipes();
    files();
    ExitProcess(42);
}
