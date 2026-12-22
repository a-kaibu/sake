/*
 * 完了ポート (kernel32 の CreateIoCompletionPort・GetQueuedCompletionStatus・GetQueuedCompletionStatusEx・
 * PostQueuedCompletionStatus) の縦断シナリオ。
 *
 * - 作り方と、ファイルを結ぶこと・結べないもの、答えと最後のエラー。
 * - 頼んだ通知の順・欄、時間切れ、まとめて受けること、ポートを閉じること。
 * - 位置を渡す読み書きが済んだ通知: 終わりの読み、イベントの下位のビット、飛ばす設定、閉じたファイル。
 * - 待つスレッドの起きる順 (イベントで揃える) と、同時に動く数の上限。
 */
#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

typedef struct {
    DWORD key;
    OVERLAPPED *overlapped;
    DWORD internal;
    DWORD count;
} ENTRY;

IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *count, DWORD *key, OVERLAPPED **overlapped, DWORD milliseconds);
IMPORT BOOL WINAPI GetQueuedCompletionStatusEx(HANDLE port, ENTRY *entries, DWORD room, DWORD *removed, DWORD milliseconds,
                                               BOOL alertable);
IMPORT BOOL WINAPI PostQueuedCompletionStatus(HANDLE port, DWORD count, DWORD key, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI SetFileCompletionNotificationModes(HANDLE file, unsigned char flags);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI GetTickCount(void);

#define MARK 0x1234u
#define NAME "sake_iocp.bin"
#define READ_WRITE 0xC0000000u
#define ASYNC 0x40000000u
#define BAD ((HANDLE)0x7777u)

static char bytes[64];
static OVERLAPPED *const poison = (OVERLAPPED *)0x55555555u;

static void field(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void say(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    field(" returned", (DWORD)ok);
    field(" error", error);
    put("\r\n");
}

/* 通知を一つ受けて、答えと欄を書く。`expected` は指すはずの OVERLAPPED。 */
static void take(const char *name, HANDLE port, const OVERLAPPED *expected, DWORD ms) {
    DWORD count = 0x5555u;
    DWORD key = 0x6666u;
    OVERLAPPED *overlapped = poison;
    BOOL ok;
    SetLastError(MARK);
    ok = GetQueuedCompletionStatus(port, &count, &key, &overlapped, ms);
    say(name, ok);
    field("  count", count);
    field(" key", key);
    field(" null", overlapped == NULL);
    field(" untouched", overlapped == poison);
    field(" expected", overlapped == expected);
    put("\r\n");
}

static void fill(OVERLAPPED *o, DWORD offset, HANDLE signal) {
    o->internal = 0x11111111u;
    o->internal_high = 0x22222222u;
    o->offset = offset;
    o->offset_high = 0;
    o->event = signal;
}

static void many(const char *name, HANDLE port, DWORD room, DWORD ms) {
    ENTRY entries[4];
    DWORD removed = 0x5555u;
    DWORD i;
    BOOL ok;
    for (i = 0; i < 4; i++) {
        entries[i].key = entries[i].internal = entries[i].count = 0x6666u;
        entries[i].overlapped = poison;
    }
    SetLastError(MARK);
    ok = GetQueuedCompletionStatusEx(port, entries, room, &removed, ms, FALSE);
    say(name, ok);
    line("  removed", removed);
    for (i = 0; i < 4; i++) {
        field("  key", entries[i].key);
        field(" overlapped", (DWORD)entries[i].overlapped < 0x100u || entries[i].overlapped == poison ? (DWORD)entries[i].overlapped : 1u);
        field(" internal", entries[i].internal);
        field(" count", entries[i].count);
        put("\r\n");
    }
}

static HANDLE open(DWORD flags) {
    return CreateFileA(NAME, READ_WRITE, 3, NULL, 3, flags | 0x80u, NULL);
}

static void creation(void) {
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    HANDLE file = open(ASYNC);
    HANDLE plain = open(0);
    HANDLE port, other;
    SetLastError(MARK);
    port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 1, 0);
    say("create", port != NULL);
    SetLastError(MARK);
    other = CreateIoCompletionPort(INVALID_HANDLE_VALUE, port, 1, 0);
    say("create.existing", other == port);
    line("  null", other == NULL);
    SetLastError(MARK);
    say("bind", CreateIoCompletionPort(file, port, 7, 0) == port);
    SetLastError(MARK);
    say("bind.twice", CreateIoCompletionPort(file, port, 8, 0) != NULL);
    SetLastError(MARK);
    say("bind.sync", CreateIoCompletionPort(plain, port, 7, 0) != NULL);
    SetLastError(MARK);
    say("bind.bad_file", CreateIoCompletionPort(BAD, port, 7, 0) != NULL);
    SetLastError(MARK);
    say("bind.null_file", CreateIoCompletionPort(NULL, port, 7, 0) != NULL);
    SetLastError(MARK);
    say("bind.event", CreateIoCompletionPort(event, port, 7, 0) != NULL);
    CloseHandle(file);
    file = open(ASYNC);
    SetLastError(MARK);
    say("bind.bad_port", CreateIoCompletionPort(file, BAD, 7, 0) != NULL);
    SetLastError(MARK);
    say("bind.event_port", CreateIoCompletionPort(file, event, 7, 0) != NULL);
    SetLastError(MARK);
    other = CreateIoCompletionPort(file, NULL, 9, 0);
    say("create.bound", other != NULL);
    line("  another", other != port);
    SetLastError(MARK);
    say("bind.other_port", CreateIoCompletionPort(file, port, 7, 0) != NULL);
    CloseHandle(other);
    SetLastError(MARK);
    say("bind.after_close", CreateIoCompletionPort(file, port, 7, 0) != NULL);
    SetLastError(MARK);
    say("post.bad", PostQueuedCompletionStatus(BAD, 1, 2, NULL));
    SetLastError(MARK);
    say("post.event", PostQueuedCompletionStatus(event, 1, 2, NULL));
    SetLastError(MARK);
    say("post.file", PostQueuedCompletionStatus(file, 1, 2, NULL));
    take("take.bad", BAD, NULL, 0);
    take("take.event", event, NULL, 0);
    many("many.bad", BAD, 4, 0);
    SetLastError(MARK);
    say("close", CloseHandle(port));
    SetLastError(MARK);
    say("close.twice", CloseHandle(port));
    CloseHandle(event);
    CloseHandle(file);
    CloseHandle(plain);
}

static void packets(void) {
    HANDLE port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    OVERLAPPED *const one = (OVERLAPPED *)0x10u;
    OVERLAPPED *const two = (OVERLAPPED *)0x20u;
    take("empty.zero", port, NULL, 0);
    take("empty.time", port, NULL, 20);
    line("wait.empty", WaitForSingleObject(port, 0));
    SetLastError(MARK);
    say("post", PostQueuedCompletionStatus(port, 5, 6, one));
    line("wait.one", WaitForSingleObject(port, 0));
    line("wait.again", WaitForSingleObject(port, 0));
    PostQueuedCompletionStatus(port, 0xFFFFFFFFu, 0xFFFFFFFFu, two);
    PostQueuedCompletionStatus(port, 0, 0, NULL);
    take("first", port, one, 0);
    take("second", port, two, INFINITE);
    take("third", port, NULL, 10);
    line("wait.taken", WaitForSingleObject(port, 0));
    many("many.empty", port, 4, 0);
    many("many.time", port, 4, 20);
    many("many.no_room", port, 0, 0);
    PostQueuedCompletionStatus(port, 1, 2, one);
    PostQueuedCompletionStatus(port, 3, 4, two);
    PostQueuedCompletionStatus(port, 5, 6, NULL);
    many("many.two", port, 2, 0);
    many("many.rest", port, 4, INFINITE);
    CloseHandle(port);
}

static void files(void) {
    HANDLE port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    HANDLE file = open(ASYNC);
    OVERLAPPED o;
    CreateIoCompletionPort(file, port, 0x77u, 0);
    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("read", ReadFile(file, bytes, 16, NULL, &o));
    take("read.packet", port, &o, INFINITE);
    line("read.file_wait", WaitForSingleObject(file, 0));
    fill(&o, 8, event);
    SetLastError(MARK);
    say("write", WriteFile(file, bytes, 8, NULL, &o));
    line("write.event", WaitForSingleObject(event, 0));
    take("write.packet", port, &o, INFINITE);
    fill(&o, 40, NULL);
    SetLastError(MARK);
    say("across", ReadFile(file, bytes, 64, NULL, &o));
    take("across.packet", port, &o, INFINITE);
    fill(&o, 4000, NULL);
    SetLastError(MARK);
    say("end", ReadFile(file, bytes, 16, NULL, &o));
    take("end.packet", port, &o, 50);
    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("empty", ReadFile(file, bytes, 0, NULL, &o));
    take("empty.packet", port, &o, 50);
    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("bad_buffer", ReadFile(file, (void *)16, 16, NULL, &o));
    take("bad_buffer.packet", port, &o, 50);
    ResetEvent(event);
    fill(&o, 0, (HANDLE)((DWORD)event | 1u));
    SetLastError(MARK);
    say("odd", ReadFile(file, bytes, 16, NULL, &o));
    line("odd.event", WaitForSingleObject(event, 0));
    take("odd.packet", port, &o, 50);
    fill(&o, 0, NULL);
    ReadFile(file, bytes, 16, NULL, &o);
    fill(&o, 0, NULL);
    ReadFile(file, bytes, 4, NULL, &o);
    many("read.many", port, 4, 50);
    fill(&o, 0, NULL);
    ReadFile(file, bytes, 16, NULL, &o);
    CloseHandle(file);
    take("closed.packet", port, &o, 50);
    file = open(ASYNC);
    CreateIoCompletionPort(file, port, 0x78u, 0);
    SetLastError(MARK);
    say("skip", SetFileCompletionNotificationModes(file, 1));
    ResetEvent(event);
    fill(&o, 0, event);
    SetLastError(MARK);
    say("skip.read", ReadFile(file, bytes, 16, NULL, &o));
    line("skip.event", WaitForSingleObject(event, 0));
    take("skip.packet", port, &o, 50);
    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("skip.write", WriteFile(file, bytes, 8, NULL, &o));
    take("skip.write.packet", port, &o, 50);
    SetLastError(MARK);
    say("skip.off", SetFileCompletionNotificationModes(file, 0));
    fill(&o, 0, NULL);
    ReadFile(file, bytes, 16, NULL, &o);
    take("skip.still", port, &o, 50);
    fill(&o, 0, NULL);
    WriteFile(file, bytes, 8, NULL, &o);
    take("skip.still.write", port, &o, 50);
    CloseHandle(file);
    CloseHandle(event);
    CloseHandle(port);
}

typedef struct {
    HANDLE port;
    HANDLE done;
    BOOL ok;
    DWORD error;
    DWORD count;
    DWORD key;
    BOOL null;
} WAITER;

static DWORD WINAPI waits(LPVOID parameter) {
    WAITER *w = (WAITER *)parameter;
    OVERLAPPED *overlapped = poison;
    w->count = 0x5555u;
    w->key = 0x6666u;
    SetLastError(MARK);
    w->ok = GetQueuedCompletionStatus(w->port, &w->count, &w->key, &overlapped, INFINITE);
    w->error = GetLastError();
    w->null = overlapped == NULL;
    SetEvent(w->done);
    return 0;
}

static void waiting(void) {
    HANDLE port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    WAITER w[3];
    HANDLE threads[3];
    DWORD i;
    for (i = 0; i < 3; i++) {
        w[i].port = port;
        w[i].done = CreateEventA(NULL, TRUE, FALSE, NULL);
        threads[i] = CreateThread(NULL, 0, waits, &w[i], 0, NULL);
        Sleep(50);
    }
    PostQueuedCompletionStatus(port, 0, 0xAu, NULL);
    Sleep(50);
    for (i = 0; i < 3; i++) {
        line("woken", WaitForSingleObject(w[i].done, 0));
    }
    PostQueuedCompletionStatus(port, 0, 0xBu, NULL);
    Sleep(50);
    for (i = 0; i < 3; i++) {
        line("woken.second", WaitForSingleObject(w[i].done, 0));
    }
    SetLastError(MARK);
    say("close.waited", CloseHandle(port));
    for (i = 0; i < 3; i++) {
        line("closed", WaitForSingleObject(w[i].done, 1000));
        field("  returned", (DWORD)w[i].ok);
        field(" error", w[i].error);
        field(" count", w[i].count);
        field(" key", w[i].key);
        line(" null", (DWORD)w[i].null);
    }
    for (i = 0; i < 3; i++) {
        WaitForSingleObject(threads[i], 1000);
        CloseHandle(threads[i]);
        CloseHandle(w[i].done);
    }
}

static DWORD WINAPI waits_many(LPVOID parameter) {
    WAITER *w = (WAITER *)parameter;
    ENTRY entries[4];
    entries[0].key = entries[0].internal = entries[0].count = 0x6666u;
    entries[0].overlapped = poison;
    w->count = 0x5555u;
    SetLastError(MARK);
    w->ok = GetQueuedCompletionStatusEx(w->port, entries, 4, &w->count, INFINITE, FALSE);
    w->error = GetLastError();
    w->key = entries[0].key;
    w->null = entries[0].overlapped == NULL;
    SetEvent(w->done);
    return 0;
}

/* まとめて受ける待ちが、一つの通知とポートの終わりで解けること。 */
static void waiting_many(const char *name, BOOL closes) {
    HANDLE port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    WAITER w;
    HANDLE thread;
    w.port = port;
    w.done = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, waits_many, &w, 0, NULL);
    Sleep(50);
    if (closes) {
        CloseHandle(port);
    } else {
        PostQueuedCompletionStatus(port, 3, 0xCu, NULL);
    }
    put(name);
    field(" waited", WaitForSingleObject(w.done, 1000));
    field(" returned", (DWORD)w.ok);
    field(" error", w.error);
    field(" removed", w.count);
    field(" key", w.key);
    line(" null", (DWORD)w.null);
    WaitForSingleObject(thread, 1000);
    CloseHandle(thread);
    CloseHandle(w.done);
    if (!closes) {
        CloseHandle(port);
    }
}

static HANDLE limited;
static HANDLE arrived[2];
static volatile LONG arrivals;
static BOOL sleeps;

/* 通知を受けて知らせ、200 ミリ秒の間、眠るか回り続ける。 */
static DWORD WINAPI works(LPVOID parameter) {
    DWORD count, key, from;
    OVERLAPPED *overlapped;
    (void)parameter;
    GetQueuedCompletionStatus(limited, &count, &key, &overlapped, INFINITE);
    SetEvent(arrived[__atomic_fetch_add(&arrivals, 1, __ATOMIC_SEQ_CST)]);
    if (sleeps) {
        Sleep(200);
    } else {
        from = GetTickCount();
        while (GetTickCount() - from < 200u) {
        }
    }
    return 0;
}

static void limit(const char *name, DWORD threads_at_once, BOOL sleeping) {
    HANDLE threads[2];
    DWORD i;
    limited = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, threads_at_once);
    arrivals = 0;
    sleeps = sleeping;
    for (i = 0; i < 2; i++) {
        arrived[i] = CreateEventA(NULL, TRUE, FALSE, NULL);
        threads[i] = CreateThread(NULL, 0, works, NULL, 0, NULL);
    }
    Sleep(50);
    PostQueuedCompletionStatus(limited, 0, 0, NULL);
    PostQueuedCompletionStatus(limited, 0, 0, NULL);
    put(name);
    field(" first", WaitForSingleObject(arrived[0], 1000));
    field(" second_soon", WaitForSingleObject(arrived[1], 80));
    field(" second", WaitForSingleObject(arrived[1], 1000));
    put("\r\n");
    for (i = 0; i < 2; i++) {
        WaitForSingleObject(threads[i], INFINITE);
        CloseHandle(threads[i]);
        CloseHandle(arrived[i]);
    }
    CloseHandle(limited);
}

void entry(void) {
    HANDLE file;
    DWORD written;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iocp: start\r\n");
    file = CreateFileA(NAME, READ_WRITE, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, bytes, sizeof bytes, &written, NULL);
    CloseHandle(file);
    creation();
    packets();
    files();
    waiting();
    waiting_many("many.waited", FALSE);
    waiting_many("many.closed", TRUE);
    limit("limit.none.spin", 2, FALSE);
    limit("limit.one.spin", 1, FALSE);
    limit("limit.one.sleep", 1, TRUE);
    DeleteFileA(NAME);
    put("iocp: end\r\n");
    ExitProcess(42);
}
