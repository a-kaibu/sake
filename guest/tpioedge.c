/*
 * 置き場で受ける読み書きの、済んでいないものがある間の操作の縦断シナリオ: 取り消して待った直後の次の読み込み、済む前の
 * CloseThreadpoolIo、済んでいない読み込みのある組の片付け。
 *
 * 読み込みは名前付きパイプで止めておき、書き込みか CancelIoEx で一つずつ済ませる。関数が呼ばれたかと、どの読み込みの
 * ものかを書く。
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

IMPORT HANDLE WINAPI CreateThreadpoolIo(HANDLE file, IoWorker function, LPVOID context, Environ *environ);
IMPORT void WINAPI StartThreadpoolIo(HANDLE io);
IMPORT void WINAPI WaitForThreadpoolIoCallbacks(HANDLE io, BOOL cancel);
IMPORT void WINAPI CloseThreadpoolIo(HANDLE io);
IMPORT BOOL WINAPI CancelIoEx(HANDLE file, OVERLAPPED *overlapped);
IMPORT HANDLE WINAPI CreateNamedPipeA(LPCSTR name, DWORD mode, DWORD pipe_mode, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout, LPVOID security);

#define PIPE "\\\\.\\pipe\\sake_tpioedge"
#define READ_WRITE 0xC0000000u
#define ASYNC 0x40000000u

static char bytes[2][64];
static OVERLAPPED reads[2];
static HANDLE server;
static HANDLE client;
static DWORD calls_seen;
static DWORD seen_which;
static DWORD seen_result;
static DWORD seen_bytes;

static void WINAPI completed(HANDLE instance, LPVOID context, OVERLAPPED *o, DWORD result, DWORD count, HANDLE io) {
    (void)instance;
    (void)context;
    (void)io;
    seen_which = o == &reads[0] ? 1u : o == &reads[1] ? 2u : 0u;
    seen_result = result;
    seen_bytes = count;
    calls_seen++;
    SetEvent(done);
}

static void connect(void) {
    server = CreateNamedPipeA(PIPE, 3 | ASYNC, 0, 1, 64, 64, 0, NULL);
    client = CreateFileA(PIPE, READ_WRITE, 0, NULL, 3, 0, NULL);
}

static void disconnect(void) {
    CloseHandle(client);
    CloseHandle(server);
}

static void read(DWORD which) {
    OVERLAPPED *o = &reads[which];
    BOOL ok;
    o->internal = 0x5555u;
    o->internal_high = 0x5555u;
    o->offset = 0;
    o->offset_high = 0;
    o->event = NULL;
    SetLastError(MARK);
    ok = ReadFile(server, bytes[which], 64, NULL, o);
    say(which ? "  read.2" : "  read.1", ok);
}

/* 関数を待ち、呼ばれれば、どの読み込みのものかと値を書く。 */
static void called(const char *name, DWORD ms) {
    if (waited(name, done, ms) != 0) {
        return;
    }
    line("    which", seen_which);
    line("    result", seen_result);
    line("    bytes", seen_bytes);
}

static void send(const char *name, DWORD size) {
    DWORD written;
    SetLastError(MARK);
    say(name, WriteFile(client, "hello!!", size, &written, NULL));
}

static void cancel(const char *name, DWORD which) {
    SetLastError(MARK);
    say(name, CancelIoEx(server, &reads[which]));
}

static HANDLE begun(Environ *environ_at) {
    HANDLE io;
    connect();
    io = CreateThreadpoolIo(server, completed, NULL, environ_at);
    StartThreadpoolIo(io);
    read(0);
    return io;
}

/* 取り消して待った後、古い読み込みが済む前に次を始める。`newer` なら新しい方を先に済ませる。 */
static void restart(const char *name, BOOL newer) {
    HANDLE io;
    put(name);
    put(":\r\n");
    calls_seen = 0;
    io = begun(NULL);
    WaitForThreadpoolIoCallbacks(io, TRUE);
    StartThreadpoolIo(io);
    read(1);
    if (newer) {
        cancel("  cancel.2", 1);
        called("  second", QUIET);
        send("  write", 3);
        called("  first", QUIET);
    } else {
        send("  write", 3);
        called("  first", QUIET);
        send("  write", 5);
        called("  second", QUIET);
    }
    line("  calls", calls_seen);
    disconnect();
    CloseThreadpoolIo(io);
}

/* 済む前に閉じる。`wait` なら取り消して待ってから、`arrive` なら書き込みで、そうでなければ取り消しで済ませる。 */
static void closing(const char *name, BOOL wait, BOOL arrive) {
    HANDLE io;
    put(name);
    put(":\r\n");
    calls_seen = 0;
    io = begun(NULL);
    if (wait) {
        WaitForThreadpoolIoCallbacks(io, TRUE);
    }
    CloseThreadpoolIo(io);
    if (arrive) {
        send("  write", 3);
    } else {
        cancel("  cancel", 0);
    }
    called("  call", QUIET);
    line("  calls", calls_seen);
    disconnect();
}

static HANDLE group;
static BOOL dropping;

static void WINAPI closes(HANDLE instance, LPVOID context, HANDLE work) {
    (void)instance;
    (void)context;
    (void)work;
    CloseThreadpoolCleanupGroupMembers(group, dropping, NULL);
    SetEvent(gate);
}

/* 済んでいない読み込みのある組を、別の仕事のスレッドで片付ける。 */
static void grouped(const char *name, BOOL drop) {
    Environ environ_at = environ();
    HANDLE work;
    put(name);
    put(":\r\n");
    calls_seen = 0;
    group = CreateThreadpoolCleanupGroup();
    environ_at.group = group;
    dropping = drop;
    ResetEvent(gate);
    begun(&environ_at);
    work = CreateThreadpoolWork(closes, NULL, NULL);
    SubmitThreadpoolWork(work);
    waited("  returned.before", gate, QUIET);
    cancel("  cancel", 0);
    waited("  returned.after", gate, SOON);
    called("  call", QUIET);
    line("  calls", calls_seen);
    WaitForThreadpoolWorkCallbacks(work, FALSE);
    CloseThreadpoolWork(work);
    CloseThreadpoolCleanupGroup(group);
    disconnect();
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tpioedge: start\r\n");
    start();
    restart("restart.old", FALSE);
    restart("restart.new", TRUE);
    closing("close.cancel", FALSE, FALSE);
    closing("close.write", FALSE, TRUE);
    closing("close.waited", TRUE, FALSE);
    grouped("group.keep", FALSE);
    grouped("group.cancel", TRUE);
    ExitProcess(42);
}
