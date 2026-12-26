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

/* 関数は別のスレッドで動くので、書かずに見た値を残し、待った側が書く (行が混ざらないように)。 */
static struct {
    BOOL bound;
    DWORD instance, context, overlapped, result, bytes, io, internal;
} seen_call;

static void WINAPI completed(HANDLE instance, LPVOID context, OVERLAPPED *o, DWORD result, DWORD count, HANDLE io) {
    seen_call.bound = FALSE;
    seen_call.instance = instance != NULL;
    seen_call.context = (DWORD)context;
    seen_call.overlapped = o == &overlapped;
    seen_call.result = result;
    seen_call.bytes = count;
    seen_call.io = io == seen_io;
    seen_call.internal = o->internal;
    calls_seen++;
    SetEvent(done);
}

static void WINAPI bound(DWORD error, DWORD count, OVERLAPPED *o) {
    seen_call.bound = TRUE;
    seen_call.result = error;
    seen_call.bytes = count;
    seen_call.overlapped = o == &overlapped;
    seen_call.internal = o->internal;
    calls_seen++;
    SetEvent(done);
}

/* 関数を `ms` まで待ち、呼ばれれば見た値を書く。 */
static void called(const char *name, DWORD ms) {
    if (waited(name, done, ms) != 0) {
        return;
    }
    if (!seen_call.bound) {
        line("  call.instance", seen_call.instance);
        line("  call.context", seen_call.context);
        line("  call.io", seen_call.io);
    }
    line("  call.overlapped", seen_call.overlapped);
    line("  call.result", seen_call.result);
    line("  call.bytes", seen_call.bytes);
    line("  call.internal", seen_call.internal);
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
        called(name, SOON);
        WaitForThreadpoolIoCallbacks(io, FALSE);
    } else {
        CancelThreadpoolIo(io);
        called(name, QUIET);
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

/* 別の仕事のスレッドで、関数を待つ。戻ったら gate を立てる。 */
static HANDLE awaited;
static BOOL dropping;

static void WINAPI awaits(HANDLE instance, LPVOID context, HANDLE work) {
    (void)instance;
    (void)context;
    (void)work;
    WaitForThreadpoolIoCallbacks(awaited, dropping);
    SetEvent(gate);
}

/* 済んでいない読み込みがある間に、待つことが戻るか。 */
static void outstanding(const char *name, HANDLE io, HANDLE server, BOOL cancel) {
    HANDLE work = CreateThreadpoolWork(awaits, NULL, NULL);
    awaited = io;
    dropping = cancel;
    ResetEvent(gate);
    put(name);
    put("\r\n");
    StartThreadpoolIo(io);
    transfer("  read", TRUE, server, 0, 16, bytes);
    SubmitThreadpoolWork(work);
    waited("  returned.before", gate, QUIET);
    SetLastError(MARK);
    say("  cancel", CancelIoEx(server, &overlapped));
    waited("  returned.after", gate, SOON);
    called("  call", SOON);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    CloseThreadpoolWork(work);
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
    called("pipe.pending", QUIET);
    SetLastError(MARK);
    say("pipe.cancel", CancelIoEx(server, &overlapped));
    called("pipe.cancelled", SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    StartThreadpoolIo(io);
    transfer("pipe.read.again", TRUE, server, 0, 16, bytes);
    SetLastError(MARK);
    say("pipe.write", WriteFile(client, "hello", 5, NULL, NULL));
    called("pipe.arrived", SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    StartThreadpoolIo(io);
    transfer("pipe.read.broken", TRUE, server, 0, 16, bytes);
    CloseHandle(client);
    called("pipe.broken", SOON);
    WaitForThreadpoolIoCallbacks(io, FALSE);
    CloseHandle(server);
    CloseThreadpoolIo(io);
    server = pipe();
    client = CreateFileA(PIPE, READ_WRITE, 0, NULL, 3, 0, NULL);
    io = make("pipe.second", server, completed, NULL);
    seen_io = io;
    outstanding("wait.outstanding", io, server, FALSE);
    outstanding("wait.cancelling", io, server, TRUE);
    CloseHandle(client);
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
        called("bound.read", SOON);
    }
    if (transfer("bound.read.end", TRUE, file, SIZE, 16, bytes)) {
        called("bound.read.end", SOON);
    }
    if (transfer("bound.write", FALSE, file, 10, 8, bytes)) {
        called("bound.write", SOON);
    }
    transfer("bound.read.bad_buffer", TRUE, file, 0, 16, (void *)16);
    called("bound.quiet", QUIET);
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
