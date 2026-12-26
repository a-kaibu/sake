/*
 * 置き場で受けるファイルの読み書き (kernel32 の CreateThreadpoolIo・StartThreadpoolIo・CancelThreadpoolIo・
 * WaitForThreadpoolIoCallbacks・CloseThreadpoolIo と BindIoCompletionCallback) の縦断シナリオ。
 *
 * - 作る答え (二度目、位置を渡さないファイル、イベント、NULL の関数、結んだ後のもう一方)。
 * - 関数へ渡る値: 読み、ファイルの終わり、書き、取り消した読み。始まらなかった読み書きの後の CancelThreadpoolIo。
 *
 * 読み書きは一つずつ待つので、順は時刻によらない。番地とハンドルの値は書かず、同じかどうかだけを書く。
 */
#include "tp.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

typedef void(WINAPI *IoWorker)(HANDLE instance, LPVOID context, OVERLAPPED *overlapped, DWORD result, DWORD bytes, HANDLE io);
typedef void(WINAPI *Completion)(DWORD error, DWORD bytes, OVERLAPPED *overlapped);

IMPORT HANDLE WINAPI CreateThreadpoolIo(HANDLE file, IoWorker function, LPVOID context, Environ *environ);
IMPORT void WINAPI StartThreadpoolIo(HANDLE io);
IMPORT void WINAPI CancelThreadpoolIo(HANDLE io);
IMPORT void WINAPI WaitForThreadpoolIoCallbacks(HANDLE io, BOOL cancel);
IMPORT void WINAPI CloseThreadpoolIo(HANDLE io);
IMPORT BOOL WINAPI BindIoCompletionCallback(HANDLE file, Completion function, DWORD flags);
IMPORT BOOL WINAPI CancelIoEx(HANDLE file, OVERLAPPED *overlapped);
IMPORT HANDLE WINAPI CreateNamedPipeA(LPCSTR name, DWORD mode, DWORD pipe_mode, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout, LPVOID security);

#define NAME "sake_tpio.bin"
#define PIPE "\\\\.\\pipe\\sake_tpio"
#define READ_WRITE 0xC0000000u
#define ASYNC 0x40000000u
#define SIZE 100u

static char bytes[256];
static OVERLAPPED overlapped;
static HANDLE seen_io;
static DWORD calls_seen;

static HANDLE open(DWORD flags) {
    return CreateFileA(NAME, READ_WRITE, 3, NULL, 3, flags | 0x80u, NULL);
}

static HANDLE pipe(void) {
    return CreateNamedPipeA(PIPE, 3 | ASYNC, 0, 1, 64, 64, 0, NULL);
}

static void WINAPI completed(HANDLE instance, LPVOID context, OVERLAPPED *o, DWORD result, DWORD count, HANDLE io) {
    line("  call.instance", instance != NULL);
    line("  call.context", (DWORD)context);
    line("  call.overlapped", o == &overlapped);
    line("  call.result", result);
    line("  call.bytes", count);
    line("  call.io", io == seen_io);
    line("  call.internal", o->internal);
    calls_seen++;
    SetEvent(done);
}

static void WINAPI bound(DWORD error, DWORD count, OVERLAPPED *o) {
    line("  call.error", error);
    line("  call.bytes", count);
    line("  call.overlapped", o == &overlapped);
    line("  call.internal", o->internal);
    calls_seen++;
    SetEvent(done);
}

static void clear(DWORD offset) {
    overlapped.internal = 0x5555u;
    overlapped.internal_high = 0x5555u;
    overlapped.offset = offset;
    overlapped.offset_high = 0;
    overlapped.event = NULL;
}

/* 一つ読み書きして、答えを書く。始まったか。 */
static BOOL transfer(const char *name, BOOL reading, HANDLE file, DWORD offset, DWORD size, void *buffer) {
    BOOL ok;
    DWORD error;
    clear(offset);
    SetLastError(MARK);
    ok = reading ? ReadFile(file, buffer, size, NULL, &overlapped) : WriteFile(file, buffer, size, NULL, &overlapped);
    error = GetLastError();
    say(name, ok);
    return ok || error == 997u;
}

/* 置き場の物を使った読み書き。始まらなければ取り消しを伝え、始まれば関数を待つ。 */
static void through(const char *name, HANDLE io, BOOL reading, HANDLE file, DWORD offset, DWORD size, void *buffer) {
    StartThreadpoolIo(io);
    if (transfer(name, reading, file, offset, size, buffer)) {
        waited(name, done, SOON);
        WaitForThreadpoolIoCallbacks(io, FALSE);
    } else {
        CancelThreadpoolIo(io);
        waited(name, done, QUIET);
    }
}

static HANDLE make(const char *name, HANDLE file, IoWorker function, Environ *environ_at) {
    HANDLE io;
    SetLastError(MARK);
    io = CreateThreadpoolIo(file, function, (LPVOID)0x1111u, environ_at);
    say(name, io != NULL);
    return io;
}

static void bind(const char *name, HANDLE file, Completion function, DWORD flags) {
    SetLastError(MARK);
    say(name, BindIoCompletionCallback(file, function, flags));
}

static void null_file(void) {
    make("  create", NULL, completed, NULL);
}

static void null_bound(void) {
    bind("  bind", NULL, bound, 0);
}

static void null_function(void) {
    HANDLE file = open(ASYNC);
    make("  create", file, NULL, NULL);
}

static void null_completion(void) {
    HANDLE file = open(ASYNC);
    bind("  bind", file, NULL, 0);
}

static void creating(void) {
    HANDLE file = open(ASYNC);
    HANDLE io = make("create", file, completed, NULL);
    make("create.again", file, completed, NULL);
    bind("bind.after", file, bound, 0);
    if (io) {
        CloseThreadpoolIo(io);
        make("create.after_close", file, completed, NULL);
        bind("bind.after_close", file, bound, 0);
    }
    CloseHandle(file);
    file = open(0);
    make("create.synchronous", file, completed, NULL);
    bind("bind.synchronous", file, bound, 0);
    CloseHandle(file);
    make("create.event", done, completed, NULL);
    bind("bind.event", done, bound, 0);
    make("create.invalid", (HANDLE)0xFFFFFFFFu, completed, NULL);
    bind("bind.invalid", (HANDLE)0xFFFFFFFFu, bound, 0);
    raising("create.null", null_file);
    raising("bind.null", null_bound);
    raising("create.no_function", null_function);
    raising("bind.no_function", null_completion);
}

static void reading(void) {
    HANDLE file = open(ASYNC);
    HANDLE io = make("io", file, completed, NULL);
    if (!io) {
        return;
    }
    seen_io = io;
    through("io.read", io, TRUE, file, 0, 16, bytes);
    through("io.read.across", io, TRUE, file, SIZE - 10, 64, bytes);
    through("io.read.end", io, TRUE, file, SIZE, 16, bytes);
    through("io.write", io, FALSE, file, 10, 8, bytes);
    through("io.write.empty", io, FALSE, file, 10, 0, bytes);
    through("io.read.bad_buffer", io, TRUE, file, 0, 16, (void *)16);
    line("  calls", calls_seen);
    CloseThreadpoolIo(io);
    CloseHandle(file);
}

static void cancelling(void) {
    HANDLE server = pipe();
    HANDLE client = CreateFileA(PIPE, READ_WRITE, 0, NULL, 3, 0, NULL);
    HANDLE io = make("pipe", server, completed, NULL);
    if (!io) {
        return;
    }
    seen_io = io;
    StartThreadpoolIo(io);
    transfer("pipe.read", TRUE, server, 0, 16, bytes);
    waited("pipe.pending", done, QUIET);
    SetLastError(MARK);
    say("pipe.cancel", CancelIoEx(server, &overlapped));
    waited("pipe.cancelled", done, SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    StartThreadpoolIo(io);
    transfer("pipe.read.again", TRUE, server, 0, 16, bytes);
    SetLastError(MARK);
    say("pipe.write", WriteFile(client, "hello", 5, NULL, NULL));
    waited("pipe.arrived", done, SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    StartThreadpoolIo(io);
    transfer("pipe.read.broken", TRUE, server, 0, 16, bytes);
    CloseHandle(client);
    waited("pipe.broken", done, SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    CloseThreadpoolIo(io);
    CloseHandle(server);
}

static void binding(void) {
    HANDLE file = open(ASYNC);
    bind("bind.flags", file, bound, 1);
    bind("bind", file, bound, 0);
    bind("bind.again", file, bound, 0);
    make("create.after_bind", file, completed, NULL);
    calls_seen = 0;
    if (transfer("bound.read", TRUE, file, 0, 16, bytes)) {
        waited("bound.read", done, SOON);
    }
    if (transfer("bound.read.end", TRUE, file, SIZE, 16, bytes)) {
        waited("bound.read.end", done, SOON);
    }
    if (transfer("bound.write", FALSE, file, 10, 8, bytes)) {
        waited("bound.write", done, SOON);
    }
    transfer("bound.read.bad_buffer", TRUE, file, 0, 16, (void *)16);
    waited("bound.quiet", done, QUIET);
    line("  calls", calls_seen);
    CloseHandle(file);
}

__declspec(noreturn) void entry(void) {
    HANDLE file;
    DWORD written;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tpio: start\r\n");
    start();
    file = CreateFileA(NAME, READ_WRITE, 0, NULL, 2, 0x80u, NULL);
    WriteFile(file, bytes, SIZE, &written, NULL);
    CloseHandle(file);
    creating();
    reading();
    cancelling();
    binding();
    ExitProcess(42);
}
