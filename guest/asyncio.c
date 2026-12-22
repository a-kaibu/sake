/*
 * 位置を渡す読み書き (kernel32 の ReadFile・WriteFile の OVERLAPPED と、GetOverlappedResult・GetOverlappedResultEx・CancelIoEx・
 * SetFileCompletionNotificationModes) の縦断シナリオ。
 *
 * - FILE_FLAG_OVERLAPPED で開いたファイルと、そうでないファイルの両方。中身は直前に書いたもの。
 * - 答え・最後のエラー・転送量、OVERLAPPED の欄 (Internal・InternalHigh・位置)、イベントとファイルの合図、ファイルの位置。
 * - 終わり、終わりをまたぐ読み、長さ 0、触れないバッファ、許されない向き、無いハンドル。
 * - 手で作った OVERLAPPED に GetOverlappedResult が答えること。
 *
 * 転送が呼び出しの中で済んだか (TRUE) 後で済むか (ERROR_IO_PENDING) も書く。
 */
#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *count, BOOL wait);
IMPORT BOOL WINAPI GetOverlappedResultEx(HANDLE file, OVERLAPPED *overlapped, DWORD *count, DWORD milliseconds, BOOL alertable);
IMPORT BOOL WINAPI CancelIoEx(HANDLE file, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI SetFileCompletionNotificationModes(HANDLE file, unsigned char flags);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high);
IMPORT BOOL WINAPI UnlockFile(HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 0x1234u
#define NAME "sake_asyncio.bin"
#define READ_WRITE 0xC0000000u
#define ONLY_READ 0x80000000u
#define ONLY_WRITE 0x40000000u
#define ASYNC 0x40000000u
#define PENDING 0x103u
#define SIZE 10000u

static char bytes[SIZE];
static HANDLE event;

static HANDLE open(DWORD access, DWORD flags) {
    return CreateFileA(NAME, access, 3, NULL, 3, flags | 0x80u, NULL);
}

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

static void fill(OVERLAPPED *o, DWORD offset, HANDLE signal) {
    o->internal = 0x11111111u;
    o->internal_high = 0x22222222u;
    o->offset = offset;
    o->offset_high = 0;
    o->event = signal;
}

static void fields(const OVERLAPPED *o, DWORD count, HANDLE file) {
    field("  count", count);
    field(" internal", o->internal);
    field(" high", o->internal_high);
    field(" offset", o->offset);
    field(" offset_high", o->offset_high);
    field(" event", WaitForSingleObject(event, 0));
    field(" at", SetFilePointer(file, 0, NULL, 1));
    put("\r\n");
}

/* 読むか書いて、答えと欄を書き、GetOverlappedResult でも聞く。 */
static void transfer(const char *name, BOOL reading, HANDLE file, DWORD offset, DWORD offset_high, DWORD size, void *buffer) {
    OVERLAPPED o;
    DWORD count = 0x5555u;
    BOOL ok;
    fill(&o, offset, event);
    o.offset_high = offset_high;
    SetEvent(event);
    SetLastError(MARK);
    ok = reading ? ReadFile(file, buffer, size, &count, &o) : WriteFile(file, buffer, size, &count, &o);
    say(name, ok);
    fields(&o, count, file);
    count = 0x5555u;
    SetLastError(MARK);
    ok = GetOverlappedResult(file, &o, &count, FALSE);
    say("  result", ok);
    line("  count", count);
}

/* ファイルの合図 (FILE_FLAG_OVERLAPPED のファイルだけ。他のファイルの合図は、キャッシュの当たり方で変わる)。 */
static void signalled(const char *name, HANDLE file, DWORD flags) {
    if (flags != 0) {
        line(name, WaitForSingleObject(file, 0));
    }
}

/* 受け付けなかった読み書きが、前の合図をどう残すか。 */
static void leaves(const char *name, BOOL reading, HANDLE file, HANDLE waited, DWORD offset, DWORD offset_high, void *buffer, HANDLE signal,
                   DWORD flags) {
    OVERLAPPED o;
    fill(&o, 0, NULL);
    WriteFile(waited, bytes, 0, NULL, &o);
    fill(&o, offset, signal);
    o.offset_high = offset_high;
    SetLastError(MARK);
    say(name, reading ? ReadFile(file, buffer, 8, NULL, &o) : WriteFile(file, buffer, 8, NULL, &o));
    signalled("  file_wait", waited, flags);
}

static void both(const char *name, DWORD flags) {
    HANDLE file = open(READ_WRITE, flags);
    HANDLE reader = open(ONLY_READ, flags);
    HANDLE writer = open(ONLY_WRITE, flags);
    OVERLAPPED o;
    DWORD count = 0x5555u;
    put(name);
    put("\r\n");
    SetFilePointer(file, 77, NULL, 0);
    transfer("read", TRUE, file, 256, 0, 16, bytes);
    line("  first", (DWORD)(unsigned char)bytes[0]);
    transfer("read.across", TRUE, file, SIZE - 10, 0, 64, bytes);
    transfer("read.end", TRUE, file, SIZE, 0, 64, bytes);
    transfer("read.beyond", TRUE, file, SIZE + 4000, 0, 64, bytes);
    transfer("read.far", TRUE, file, 0, 1, 64, bytes);
    transfer("read.empty", TRUE, file, 5, 0, 0, bytes);
    transfer("read.empty.end", TRUE, file, SIZE, 0, 0, bytes);
    transfer("read.bad_buffer", TRUE, file, 0, 0, 16, (void *)16);
    transfer("read.refused", TRUE, writer, 0, 0, 16, bytes);
    transfer("read.null_handle", TRUE, NULL, 0, 0, 16, bytes);
    transfer("read.event_handle", TRUE, event, 0, 0, 16, bytes);
    transfer("write", FALSE, file, 512, 0, 32, bytes);
    transfer("write.empty", FALSE, file, 512, 0, 0, bytes);
    transfer("write.bad_buffer", FALSE, file, 512, 0, 16, (void *)16);
    transfer("write.refused", FALSE, reader, 0, 0, 16, bytes);
    transfer("write.null_handle", FALSE, NULL, 0, 0, 16, bytes);
    transfer("write.append", FALSE, file, 0xFFFFFFFFu, 0xFFFFFFFFu, 8, bytes);
    line("  size", GetFileSize(file, NULL));
    transfer("write.beyond", FALSE, file, SIZE + 100, 0, 8, bytes);
    line("  size", GetFileSize(file, NULL));
    transfer("read.gap", TRUE, file, SIZE + 50, 0, 8, bytes);
    line("  first", (DWORD)(unsigned char)bytes[0]);
    transfer("read.negative", TRUE, file, 0xFFFFFFFFu, 0xFFFFFFFFu, 8, bytes);
    transfer("read.current", TRUE, file, 0xFFFFFFFEu, 0xFFFFFFFFu, 8, bytes);
    transfer("read.high", TRUE, file, 0, 0x80000000u, 8, bytes);
    transfer("write.current", FALSE, file, 0xFFFFFFFEu, 0xFFFFFFFFu, 8, bytes);
    transfer("write.high", FALSE, file, 0, 0x80000000u, 8, bytes);
    SetLastError(MARK);
    say("lock", LockFile(writer, 100, 0, 10, 0));
    transfer("read.locked", TRUE, file, 96, 0, 8, bytes);
    transfer("write.locked", FALSE, file, 96, 0, 8, bytes);
    transfer("read.locked.empty", TRUE, file, 104, 0, 0, bytes);
    UnlockFile(writer, 100, 0, 10, 0);

    SetLastError(MARK);
    say("no_overlapped", ReadFile(file, bytes, 16, &count, NULL));
    line("  count", count);
    count = 0x5555u;
    SetLastError(MARK);
    say("no_overlapped.write", WriteFile(file, bytes, 0, &count, NULL));
    line("  count", count);

    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("no_count", ReadFile(file, bytes, 16, NULL, &o));
    field("  internal", o.internal);
    line(" high", o.internal_high);
    signalled("  file_wait", file, flags);
    signalled("  file_wait.again", file, flags);
    count = 0x5555u;
    SetLastError(MARK);
    say("  result", GetOverlappedResult(file, &o, &count, TRUE));
    line("  count", count);

    fill(&o, 0, event);
    ReadFile(file, bytes, 16, NULL, &o);
    line("with_event.event", WaitForSingleObject(event, INFINITE));
    signalled("with_event.file_wait", file, flags);
    fill(&o, 0, event);
    WriteFile(file, bytes, 16, NULL, &o);
    signalled("with_event.write.file_wait", file, flags);
    fill(&o, 0, NULL);
    WriteFile(file, bytes, 16, NULL, &o);
    signalled("no_event.write.file_wait", file, flags);

    leaves("leaves.end", TRUE, file, file, SIZE + 4000, 0, bytes, NULL, flags);
    leaves("leaves.bad_read", TRUE, file, file, 0, 0, (void *)16, NULL, flags);
    leaves("leaves.bad_write", FALSE, file, file, 0, 0, (void *)16, NULL, flags);
    leaves("leaves.negative", TRUE, file, file, 0, 0x80000000u, bytes, NULL, flags);
    leaves("leaves.bad_event", TRUE, file, file, 0, 0, bytes, (HANDLE)0x7777u, flags);
    leaves("leaves.refused", TRUE, writer, writer, 0, 0, bytes, NULL, flags);
    LockFile(writer, 100, 0, 10, 0);
    leaves("leaves.locked_write", FALSE, file, file, 100, 0, bytes, NULL, flags);
    leaves("leaves.locked_read", TRUE, file, file, 100, 0, bytes, NULL, flags);
    UnlockFile(writer, 100, 0, 10, 0);
    ReadFile(file, bytes, 16, NULL, NULL);
    signalled("leaves.no_overlapped", file, flags);
    SetFilePointer(file, 8, NULL, 0);
    SetLastError(MARK);
    say("nothing.read", ReadFile(file, bytes, 16, NULL, NULL));
    line("  at", SetFilePointer(file, 0, NULL, 1));
    SetLastError(MARK);
    say("nothing.write", WriteFile(file, bytes, 16, NULL, NULL));
    line("  at", SetFilePointer(file, 0, NULL, 1));
    SetLastError(MARK);
    say("nothing.bad_buffer", ReadFile(file, (void *)16, 16, NULL, NULL));
    SetFilePointer(file, SIZE + 4000, NULL, 0);
    SetLastError(MARK);
    say("nothing.end", ReadFile(file, bytes, 16, NULL, NULL));
    line("  at", SetFilePointer(file, 0, NULL, 1));
    SetFilePointer(file, 77, NULL, 0);

    ResetEvent(event);
    fill(&o, SIZE + 4000, event);
    SetLastError(MARK);
    say("end.reset_event", ReadFile(file, bytes, 16, NULL, &o));
    line("  event", WaitForSingleObject(event, 0));
    ResetEvent(event);
    fill(&o, 0, (HANDLE)((DWORD)event | 1u));
    SetLastError(MARK);
    say("odd_event", ReadFile(file, bytes, 16, NULL, &o));
    line("  event", WaitForSingleObject(event, 0));
    fill(&o, 0, (HANDLE)0x7777u);
    count = 0x5555u;
    SetLastError(MARK);
    say("bad_event", ReadFile(file, bytes, 16, &count, &o));
    field("  count", count);
    field(" internal", o.internal);
    line(" high", o.internal_high);

    SetLastError(MARK);
    say("cancel.none", CancelIoEx(file, NULL));
    SetLastError(MARK);
    say("cancel.done", CancelIoEx(file, &o));
    SetLastError(MARK);
    say("modes.zero", SetFileCompletionNotificationModes(file, 0));
    SetLastError(MARK);
    say("modes.bad", SetFileCompletionNotificationModes(file, 4));
    SetLastError(MARK);
    say("modes.event_only", SetFileCompletionNotificationModes(writer, 2));
    fill(&o, 0, NULL);
    WriteFile(writer, bytes, 16, NULL, &o);
    signalled("  file_wait", writer, flags);
    SetLastError(MARK);
    say("modes.back", SetFileCompletionNotificationModes(writer, 0));
    fill(&o, 0, NULL);
    WriteFile(writer, bytes, 16, NULL, &o);
    signalled("  file_wait", writer, flags);
    SetLastError(MARK);
    say("modes.port_only", SetFileCompletionNotificationModes(reader, 1));
    fill(&o, 0, NULL);
    ReadFile(reader, bytes, 16, NULL, &o);
    signalled("  file_wait", reader, flags);
    SetLastError(MARK);
    say("modes.both", SetFileCompletionNotificationModes(file, 3));
    transfer("modes.read", TRUE, file, 0, 0, 16, bytes);
    ResetEvent(event);
    fill(&o, 0, NULL);
    SetLastError(MARK);
    say("modes.no_event", ReadFile(file, bytes, 16, NULL, &o));
    signalled("  file_wait", file, flags);
    CloseHandle(file);
    SetFilePointer(reader, 0, NULL, 0);
    signalled("fresh.file_wait", reader, flags);
    CloseHandle(reader);
    CloseHandle(writer);
}

/* 手で作った OVERLAPPED の答え。 */
static void made(const char *name, HANDLE file, DWORD status, HANDLE signal, BOOL wait) {
    OVERLAPPED o;
    DWORD count = 0x5555u;
    fill(&o, 0, signal);
    o.internal = status;
    o.internal_high = 0x44u;
    SetLastError(MARK);
    say(name, GetOverlappedResult(file, &o, &count, wait));
    line("  count", count);
}

static void made_ex(const char *name, HANDLE file, DWORD status, HANDLE signal, DWORD ms) {
    OVERLAPPED o;
    DWORD count = 0x5555u;
    fill(&o, 0, signal);
    o.internal = status;
    o.internal_high = 0x44u;
    SetLastError(MARK);
    say(name, GetOverlappedResultEx(file, &o, &count, ms, FALSE));
    line("  count", count);
}

static OVERLAPPED *later;

static DWORD WINAPI finishes(LPVOID parameter) {
    Sleep(50);
    later->internal_high = 0x99u;
    later->internal = 0;
    SetEvent((HANDLE)parameter);
    return 0;
}

static void results(void) {
    static OVERLAPPED o;
    HANDLE file = open(READ_WRITE, ASYNC);
    HANDLE thread;
    DWORD count = 0x5555u;
    ResetEvent(event);
    made("made.success", file, 0, event, FALSE);
    made("made.success.bad_handle", (HANDLE)0x7777u, 0, event, FALSE);
    made("made.end", file, 0xC0000011u, event, FALSE);
    made("made.cancelled", file, 0xC0000120u, event, TRUE);
    made("made.overflow", file, 0x80000005u, event, FALSE);
    made("made.denied", file, 0xC0000022u, event, FALSE);
    made("made.broken_pipe", file, 0xC000014Bu, event, FALSE);
    made("made.information", file, 0x40000000u, event, FALSE);
    made("made.pending", file, PENDING, event, FALSE);
    made("made.pending.bad_handle", (HANDLE)0x7777u, PENDING, NULL, FALSE);
    made("made.pending.wait_bad_handle", (HANDLE)0x7777u, PENDING, NULL, TRUE);
    made("made.pending.wait_bad_event", file, PENDING, (HANDLE)0x7777u, TRUE);
    SetEvent(event);
    made("made.pending.signalled", file, PENDING, event, TRUE);
    line("  event", WaitForSingleObject(event, 0));
    made_ex("ex.pending.signalled", file, PENDING, event, 20);
    ResetEvent(event);
    made_ex("ex.success", file, 0, event, 0);
    made_ex("ex.pending.zero", file, PENDING, event, 0);
    made_ex("ex.pending.time", file, PENDING, event, 20);
    made_ex("ex.end", file, 0xC0000011u, event, 0);
    made_ex("ex.pending.bad_handle", (HANDLE)0x7777u, PENDING, NULL, 20);
    fill(&o, 0, event);
    o.internal = PENDING;
    later = &o;
    thread = CreateThread(NULL, 0, finishes, event, 0, NULL);
    SetLastError(MARK);
    say("made.waited", GetOverlappedResult(file, &o, &count, TRUE));
    line("  count", count);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    ResetEvent(event);
    fill(&o, 0, event);
    o.internal = PENDING;
    thread = CreateThread(NULL, 0, finishes, event, 0, NULL);
    SetLastError(MARK);
    say("ex.waited", GetOverlappedResultEx(file, &o, &count, 5000, FALSE));
    line("  count", count);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    CloseHandle(file);
    SetLastError(MARK);
    say("cancel.bad", CancelIoEx((HANDLE)0x7777u, NULL));
    SetLastError(MARK);
    say("cancel.event", CancelIoEx(event, NULL));
    SetLastError(MARK);
    say("modes.bad_handle", SetFileCompletionNotificationModes((HANDLE)0x7777u, 1));
    SetLastError(MARK);
    say("modes.event", SetFileCompletionNotificationModes(event, 1));
}

static void create(void) {
    DWORD i, written;
    HANDLE file = CreateFileA(NAME, READ_WRITE, 0, NULL, 2, 0x80, NULL);
    for (i = 0; i < SIZE; i++) {
        bytes[i] = (char)(i / 7u);
    }
    WriteFile(file, bytes, SIZE, &written, NULL);
    CloseHandle(file);
}

void entry(void) {
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("asyncio: start\r\n");
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    create();
    both("async", ASYNC);
    create();
    both("sync", 0);
    results();
    SetLastError(MARK);
    file = CreateFileA("sake_asyncio.none", ONLY_READ, 1, NULL, 3, ASYNC, NULL);
    say("open.missing", file == INVALID_HANDLE_VALUE);
    SetLastError(MARK);
    say("nothing.output", WriteFile(out, "output\r\n", 8, NULL, NULL));
    DeleteFileA(NAME);
    put("asyncio: end\r\n");
    ExitProcess(42);
}
