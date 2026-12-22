/*
 * 名前の無いパイプ (CreatePipe) の読み書き、覗き見、閉じた後、待ち、置ける量。
 */
#include "out.h"

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} SecurityAttributes;

IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, SecurityAttributes *attributes, DWORD size);
IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);
IMPORT BOOL WINAPI SetStdHandle(DWORD id, HANDLE handle);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *position, DWORD method);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD bytes_low, DWORD bytes_high);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, void *creation, void *access, void *write);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, void *information);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE handle, HANDLE to, HANDLE *made, DWORD access, BOOL inherit,
                                   DWORD options);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define SENTINEL 0x1234u
#define STD_INPUT_HANDLE ((DWORD)-10)

static char bytes[8192];
static char into[8192];

static void put_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    put(&digits[at]);
}

static void say(const char *name, BOOL answer, DWORD count) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_dec((DWORD)answer);
    put(" ");
    put_dec(count);
    put(" ");
    put_dec(error);
    put("\r\n");
}

static void do_read(const char *name, HANDLE pipe, DWORD len) {
    DWORD count = 0x77;
    BOOL answer;
    DWORD i;
    for (i = 0; i < 16; i++) {
        into[i] = '-';
    }
    SetLastError(SENTINEL);
    answer = ReadFile(pipe, into, len, &count, NULL);
    say(name, answer, count);
    into[8] = 0;
    put(" [");
    put(into);
    put("]\r\n");
}

static void do_write(const char *name, HANDLE pipe, const char *data, DWORD len) {
    DWORD count = 0x77;
    BOOL answer;
    SetLastError(SENTINEL);
    answer = WriteFile(pipe, data, len, &count, NULL);
    say(name, answer, count);
}

static void do_peek(const char *name, HANDLE pipe, DWORD len) {
    DWORD count = 0x77;
    DWORD available = 0x77;
    DWORD left = 0x77;
    BOOL answer;
    SetLastError(SENTINEL);
    answer = PeekNamedPipe(pipe, into, len, &count, &available, &left);
    say(name, answer, count);
    put(" ");
    put_dec(available);
    put(" ");
    put_dec(left);
    put("\r\n");
}

static void make(HANDLE *read, HANDLE *write, DWORD size) {
    if (!CreatePipe(read, write, NULL, size)) {
        put("CreatePipe failed\r\n");
        ExitProcess(1);
    }
}

/* 別のスレッドの読み書き。終わると印を立てる。 */
typedef struct {
    HANDLE pipe;
    DWORD len;
    BOOL reads;
    BOOL answer;
    DWORD count;
    DWORD error;
    char data[8192];
} Work;
static Work work;

static DWORD WINAPI worker(LPVOID unused) {
    (void)unused;
    SetLastError(SENTINEL);
    work.count = 0x77;
    work.answer = work.reads ? ReadFile(work.pipe, work.data, work.len, &work.count, NULL)
                             : WriteFile(work.pipe, work.data, work.len, &work.count, NULL);
    work.error = GetLastError();
    return 0;
}

static HANDLE peeked;
static BOOL peek_answer;
static DWORD peek_available;

static DWORD WINAPI peeker(LPVOID unused) {
    (void)unused;
    peek_available = 0x77;
    peek_answer = PeekNamedPipe(peeked, NULL, 0, NULL, &peek_available, NULL);
    return 0;
}

static HANDLE begin(HANDLE pipe, BOOL reads, DWORD len) {
    work.pipe = pipe;
    work.reads = reads;
    work.len = len;
    return CreateThread(NULL, 0, worker, NULL, 0, NULL);
}

/* 終わっていれば結果、まだなら待ちと書く。 */
static BOOL finished(const char *name, HANDLE thread) {
    put(name);
    if (WaitForSingleObject(thread, 150) != WAIT_OBJECT_0) {
        put("=waits\r\n");
        return FALSE;
    }
    SetLastError(work.error);
    say("", work.answer, work.count);
    CloseHandle(thread);
    return TRUE;
}

static void basics(void) {
    HANDLE r = NULL;
    HANDLE w = NULL;
    HANDLE copy = NULL;
    DWORD high = 0x77;
    DWORD low;
    LONGLONG wide = 0x77;
    char info[64];
    BOOL answer;
    SetLastError(SENTINEL);
    answer = CreatePipe(&r, &w, NULL, 0);
    say("create", answer, r != NULL && w != NULL && r != w);
    SetLastError(SENTINEL);
    low = GetFileType(r);
    say("type.read", TRUE, low);
    low = GetFileType(w);
    say("type.write", TRUE, low);
    do_peek("peek.empty", r, 4);
    do_write("write5", w, "abcde", 5);
    do_peek("peek3", r, 3);
    do_peek("peek10", r, 10);
    do_peek("peek0", r, 0);
    do_peek("peek.writer", w, 3);
    SetLastError(SENTINEL);
    answer = PeekNamedPipe(r, NULL, 0, NULL, NULL, NULL);
    say("peek.nothing", answer, 0);
    low = 0x77;
    SetLastError(SENTINEL);
    answer = PeekNamedPipe(r, NULL, 0, NULL, &low, NULL);
    say("peek.available", answer, low);
    low = 0x77;
    SetLastError(SENTINEL);
    answer = PeekNamedPipe(r, NULL, 3, &low, NULL, NULL);
    say("peek.null3", answer, low);
    do_read("read3", r, 3);
    do_write("write4", w, "fghi", 4);
    do_read("read10", r, 10);
    do_write("write0", w, "", 0);
    do_peek("peek.zero", r, 4);
    do_write("write2", w, "jk", 2);
    do_peek("peek.zero2", r, 4);
    do_read("read.zero", r, 4);
    do_peek("peek.after", r, 4);
    do_write("write2b", w, "lm", 2);
    do_read("read0", r, 0);
    do_read("read.rest", r, 4);
    do_read("read.writer", w, 4);
    do_write("write.reader", r, "x", 1);
    do_read("read0.writer", w, 0);
    do_write("write0.reader", r, "x", 0);
    do_write("write.badbuffer", w, (const char *)16, 4);
    do_write("write2c", w, "no", 2);
    {
        DWORD count = 0x77;
        SetLastError(SENTINEL);
        answer = ReadFile(r, (void *)16, 4, &count, NULL);
        say("read.badbuffer", answer, count);
        do_peek("peek.afterbad", r, 4);
        SetLastError(SENTINEL);
        count = 0x77;
        answer = PeekNamedPipe(r, (void *)16, 4, &count, NULL, NULL);
        say("peek.badbuffer", answer, count);
    }

    SetLastError(SENTINEL);
    low = GetFileSize(r, &high);
    say("size", (BOOL)low, high);
    SetLastError(SENTINEL);
    low = GetFileSize(w, NULL);
    say("size.writer", (BOOL)low, 0);
    SetLastError(SENTINEL);
    answer = GetFileSizeEx(r, &wide);
    say("sizeex", answer, (DWORD)wide);
    SetLastError(SENTINEL);
    low = SetFilePointer(r, 0, NULL, 1);
    say("seek.current", (BOOL)low, 0);
    SetLastError(SENTINEL);
    low = SetFilePointer(w, 3, NULL, 0);
    say("seek.begin", (BOOL)low, 0);
    SetLastError(SENTINEL);
    low = SetFilePointer(w, 0, NULL, 2);
    say("seek.end", (BOOL)low, 0);
    SetLastError(SENTINEL);
    answer = SetFilePointerEx(r, 0, &wide, 1);
    say("seekex", answer, (DWORD)wide);
    SetLastError(SENTINEL);
    answer = SetEndOfFile(w);
    say("setend.writer", answer, 0);
    SetLastError(SENTINEL);
    answer = SetEndOfFile(r);
    say("setend.reader", answer, 0);
    SetLastError(SENTINEL);
    answer = LockFile(r, 0, 0, 1, 0);
    say("lock", answer, 0);
    SetLastError(SENTINEL);
    answer = GetFileTime(r, info, info + 8, info + 16);
    say("time", answer, 0);
    SetLastError(SENTINEL);
    answer = GetFileInformationByHandle(r, info);
    say("information", answer, 0);
    {
        int i;
        for (i = 0; i < 13; i++) {
            line(" information", i == 7 || i >= 11 ? 0 : ((DWORD *)(void *)info)[i]);
        }
    }
    SetLastError(SENTINEL);
    answer = FlushFileBuffers(r);
    say("flush.reader", answer, 0);
    do_read("read.no", r, 8);
    SetLastError(SENTINEL);
    answer = FlushFileBuffers(w);
    say("flush.writer", answer, 0);
    SetLastError(SENTINEL);
    low = WaitForSingleObject(r, 0);
    say("wait.reader", (BOOL)low, 0);
    SetLastError(SENTINEL);
    low = WaitForSingleObject(w, 0);
    say("wait.writer", (BOOL)low, 0);

    SetLastError(SENTINEL);
    answer = DuplicateHandle(GetCurrentProcess(), w, GetCurrentProcess(), &copy, 0, FALSE, 2);
    say("duplicate", answer, copy != NULL && copy != w);
    CloseHandle(w);
    do_write("write.copy", copy, "pq", 2);
    do_peek("peek.copy", r, 4);
    CloseHandle(copy);
    do_peek("peek.closed", r, 4);
    do_read("read.closed", r, 1);
    do_read("read.closed2", r, 4);
    do_read("read.ended", r, 4);
    do_read("read0.ended", r, 0);
    do_peek("peek.ended", r, 4);
    CloseHandle(r);

    make(&r, &w, 0);
    do_write("write.before", w, "rs", 2);
    CloseHandle(r);
    do_write("write.noreader", w, "tu", 2);
    do_write("write0.noreader", w, "", 0);
    SetLastError(SENTINEL);
    answer = FlushFileBuffers(w);
    say("flush.noreader", answer, 0);
    CloseHandle(w);

    make(&r, &w, 0);
    do_write("write0.first", w, "", 0);
    CloseHandle(w);
    do_read("read.onlyzero", r, 4);
    do_read("read.onlyzero2", r, 4);
    CloseHandle(r);

    do_peek("peek.invalid", (HANDLE)0x7770, 4);
    {
        HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
        do_peek("peek.event", event, 4);
        CloseHandle(event);
    }
    {
        HANDLE file = CreateFileA("pipe.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x04000080u, NULL);
        do_peek("peek.file", file, 4);
        CloseHandle(file);
    }
}

static void waits(void) {
    HANDLE peek_thread;
    HANDLE r;
    HANDLE w;
    HANDLE thread;
    make(&r, &w, 0);
    thread = begin(r, TRUE, 10);
    finished("reader.empty", thread);
    /* 同じハンドルの覗き見は、待っている読み出しが済むまで待つ。 */
    peeked = r;
    peek_thread = CreateThread(NULL, 0, peeker, NULL, 0, NULL);
    line("peeker.waits", WaitForSingleObject(peek_thread, 150));
    do_write("reader.write", w, "abcd", 4);
    finished("reader.woken", thread);
    line("peeker.done", WaitForSingleObject(peek_thread, 1000));
    say("peeker", peek_answer, peek_available);
    CloseHandle(peek_thread);
    do_peek("reader.left", r, 4);
    thread = begin(r, TRUE, 2);
    finished("short.empty", thread);
    do_write("short.write", w, "efghi", 5);
    finished("short.woken", thread);
    do_read("short.rest", r, 8);
    thread = begin(r, TRUE, 4);
    finished("zero.empty", thread);
    do_write("zero.write", w, "", 0);
    if (!finished("zero.woken", thread)) {
        do_write("zero.write2", w, "j", 1);
        finished("zero.woken2", thread);
    }
    thread = begin(r, TRUE, 0);
    if (!finished("read0.empty", thread)) {
        do_write("read0.write", w, "k", 1);
        finished("read0.woken", thread);
        do_read("read0.rest", r, 4);
    }
    thread = begin(r, TRUE, 4);
    finished("close.empty", thread);
    CloseHandle(w);
    finished("close.woken", thread);
    CloseHandle(r);

    make(&r, &w, 16);
    thread = begin(w, FALSE, 16);
    if (!finished("full16", thread)) {
        do_read("full16.read", r, 16);
        finished("full16.woken", thread);
    } else {
        do_read("full16.read", r, 16);
    }
    thread = begin(w, FALSE, 40);
    if (!finished("full40", thread)) {
        do_peek("full40.peek", r, 8);
        do_read("full40.read4", r, 4);
        if (!finished("full40.after4", thread)) {
            do_peek("full40.peek4", r, 8);
            do_read("full40.read16", r, 16);
            if (!finished("full40.after20", thread)) {
                do_read("full40.read8", r, 8);
                finished("full40.after28", thread);
            }
        }
        do_peek("full40.rest", r, 8);
    }
    CloseHandle(r);
    CloseHandle(w);

    /* 途中まで読んだ書き込みの、読んだ分の置き場がすぐ空くか。 */
    make(&r, &w, 16);
    do_write("part.write16", w, "0123456789abcdef", 16);
    do_read("part.read4", r, 4);
    thread = begin(w, FALSE, 4);
    if (!finished("part.write4", thread)) {
        do_peek("part.peek", r, 8);
        do_read("part.read1", r, 1);
        if (!finished("part.after1", thread)) {
            do_read("part.read11", r, 11);
            finished("part.after11", thread);
        }
    }
    do_peek("part.rest", r, 8);
    CloseHandle(r);
    CloseHandle(w);

    make(&r, &w, 16);
    do_write("pair.write6", w, "012345", 6);
    do_write("pair.write10", w, "6789abcdef", 10);
    do_read("pair.read8", r, 8);
    thread = begin(w, FALSE, 7);
    if (!finished("pair.write7", thread)) {
        do_read("pair.read1", r, 1);
        if (!finished("pair.after1", thread)) {
            do_read("pair.read7", r, 7);
            finished("pair.after7", thread);
        }
    }
    CloseHandle(r);
    CloseHandle(w);

    make(&r, &w, 0);
    thread = begin(w, FALSE, 6000);
    if (!finished("big", thread)) {
        DWORD steps;
        do_peek("big.peek", r, 8);
        for (steps = 0; steps < 7; steps++) {
            do_read("big.read", r, 1000);
            if (finished("big.after", thread)) {
                break;
            }
        }
        do_peek("big.rest", r, 8);
    }
    CloseHandle(r);
    CloseHandle(w);

    make(&r, &w, 0);
    thread = begin(w, FALSE, 6000);
    if (!finished("noreader", thread)) {
        CloseHandle(r);
        finished("noreader.woken", thread);
    }
    CloseHandle(w);

    /* 流しきるまで待つ。 */
    make(&r, &w, 0);
    do_write("flush.write", w, "abc", 3);
}

/* 読む側が読まないときに、待たずに書ける量。 */
static HANDLE filled;
static volatile LONG chunk;
static volatile LONG chunks;
static DWORD filled_error;

static DWORD WINAPI filler(LPVOID unused) {
    DWORD count;
    (void)unused;
    while (WriteFile(filled, bytes, (DWORD)chunk, &count, NULL)) {
        chunks++;
    }
    filled_error = GetLastError();
    return 0;
}

static void fill(DWORD size, LONG unit) {
    HANDLE r;
    HANDLE w;
    HANDLE thread;
    LONG before;
    DWORD available = 0;
    make(&r, &w, size);
    filled = w;
    chunk = unit;
    chunks = 0;
    thread = CreateThread(NULL, 0, filler, NULL, 0, NULL);
    do {
        before = chunks;
        Sleep(60);
    } while (before != chunks);
    PeekNamedPipe(r, NULL, 0, NULL, &available, NULL);
    put("fill ");
    put_dec(size);
    put(" by ");
    put_dec((DWORD)unit);
    put("=");
    put_dec((DWORD)chunks);
    put(" ");
    put_dec(available);
    CloseHandle(r);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    put(" ");
    put_dec(filled_error);
    put("\r\n");
    CloseHandle(w);
}

static void handles(void) {
    HANDLE before = GetStdHandle(STD_INPUT_HANDLE);
    HANDLE r;
    HANDLE w;
    BOOL answer;
    make(&r, &w, 0);
    SetLastError(SENTINEL);
    answer = SetStdHandle(STD_INPUT_HANDLE, r);
    say("std.set", answer, GetStdHandle(STD_INPUT_HANDLE) == r);
    SetLastError(SENTINEL);
    answer = SetStdHandle(STD_INPUT_HANDLE, (HANDLE)0x7771);
    say("std.garbage", answer, GetStdHandle(STD_INPUT_HANDLE) == (HANDLE)0x7771);
    SetLastError(SENTINEL);
    answer = SetStdHandle(STD_INPUT_HANDLE, NULL);
    say("std.null", answer, GetStdHandle(STD_INPUT_HANDLE) == NULL);
    SetLastError(SENTINEL);
    answer = SetStdHandle(5, r);
    say("std.unknown", answer, 0);
    SetLastError(SENTINEL);
    answer = SetStdHandle((DWORD)-13, r);
    say("std.unknown13", answer, 0);
    SetStdHandle(STD_INPUT_HANDLE, before);
    CloseHandle(r);
    CloseHandle(w);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    basics();
    waits();
    fill(0, 1);
    fill(0, 100);
    fill(0, 4096);
    fill(1, 1);
    fill(16, 1);
    fill(100, 7);
    fill(4096, 1000);
    fill(5000, 1);
    fill(5000, 1000);
    handles();
    ExitProcess(42);
}
