/*
 * 名前付きのパイプの非同期の端を完了ポートに結んだ時の知らせ、知らせを消す旗、端の合図、頼んだスレッドの終わり。
 */
#include "np.h"

IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *count, DWORD *key, OVERLAPPED **overlapped, DWORD milliseconds);
IMPORT BOOL WINAPI SetFileCompletionNotificationModes(HANDLE file, unsigned char flags);
IMPORT BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *count, BOOL wait);
IMPORT BOOL WINAPI CancelIo(HANDLE file);

#define N "\\\\.\\pipe\\sake.async"
#define DIGITS "0123456789abcdefghijklmnopqrstuvwxyz"

/* 受け付けた要求。 */
typedef struct {
    OVERLAPPED over;
    HANDLE pipe;
    DWORD len;
    char data[64];
} Ask;

static Ask asks[16];
static HANDLE port;

/* 要求 `ask` の今の欄とイベント。 */
static void see(const char *label, Ask *ask) {
    DWORD i;
    char one[2];
    put(label);
    put(": internal=");
    put_hex(ask->over.internal);
    field("high", ask->over.internal_high);
    if (((DWORD)(SIZE_T)ask->over.event & ~1u) != 0) {
        field("event", WaitForSingleObject((HANDLE)((SIZE_T)ask->over.event & ~(SIZE_T)1), 0) == WAIT_OBJECT_0);
    }
    field("handle", WaitForSingleObject(ask->pipe, 0) == WAIT_OBJECT_0);
    put(" [");
    one[1] = 0;
    for (i = 0; i < ask->len && i < 12u; i++) {
        one[0] = ask->data[i];
        put(one);
    }
    put("]");
    end();
}

static void ready(Ask *ask, HANDLE pipe, DWORD len) {
    DWORD i;
    if (ask->over.event == NULL) {
        ask->over.event = CreateEventA(NULL, TRUE, TRUE, NULL);
    }
    ask->over.internal = 0x11111111u;
    ask->over.internal_high = 0x2222u;
    ask->over.offset = 0;
    ask->over.offset_high = 0;
    ask->pipe = pipe;
    ask->len = len;
    for (i = 0; i < sizeof ask->data; i++) {
        ask->data[i] = '.';
    }
    SetLastError(MARK);
}

static void told(const char *label, BOOL ok, DWORD count, Ask *ask) {
    say(label, ok, GetLastError());
    field("count", count);
    end();
    see(" at once", ask);
}

static void accept(const char *label, Ask *ask, HANDLE pipe) {
    BOOL ok;
    ready(ask, pipe, 0);
    ok = ConnectNamedPipe(pipe, &ask->over);
    told(label, ok, 0x5555u, ask);
}

static void reading(const char *label, Ask *ask, HANDLE pipe, DWORD len) {
    DWORD count = 0x5555u;
    BOOL ok;
    ready(ask, pipe, len);
    ok = ReadFile(pipe, ask->data, len, &count, &ask->over);
    told(label, ok, count, ask);
}

static void writing(const char *label, Ask *ask, HANDLE pipe, const char *text) {
    DWORD count = 0x5555u;
    BOOL ok;
    ready(ask, pipe, 0);
    ok = WriteFile(pipe, text, length(text), &count, &ask->over);
    told(label, ok, count, ask);
}

static void trading(const char *label, Ask *ask, HANDLE pipe, const char *text, DWORD len) {
    DWORD count = 0x5555u;
    BOOL ok;
    ready(ask, pipe, len);
    ok = TransactNamedPipe(pipe, (void *)text, length(text), ask->data, len, &count, &ask->over);
    told(label, ok, count, ask);
}

static void take(const char *label) {
    DWORD count = 0x5555u;
    DWORD key = 0x5555u;
    OVERLAPPED *over = NULL;
    DWORD i;
    BOOL ok;
    SetLastError(MARK);
    ok = GetQueuedCompletionStatus(port, &count, &key, &over, 100);
    say(label, ok, GetLastError());
    field("count", count);
    field("key", key);
    for (i = 0; i < 16u; i++) {
        if (over == &asks[i].over) {
            field("ask", i);
        }
    }
    end();
}

static HANDLE serving(DWORD how, DWORD room) {
    return server(N, DUPLEX | ASYNC, how, 2, room);
}

static DWORD WINAPI asking(void *pipe) {
    reading("thread.read", &asks[5], (HANDLE)pipe, 4);
    return 0;
}

/* 完了ポートに結んだ端の要求を頼んだスレッドが終わる。 */
static void threads(void) {
    HANDLE one = serving(0, 16);
    HANDLE two = client(N, READ_WRITE, 0);
    HANDLE thread;
    DWORD id;
    put("== threads\r\n");
    port = CreateIoCompletionPort(one, NULL, 7, 1);
    thread = CreateThread(NULL, 0, asking, one, 0, &id);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    take("thread.gone packet");
    see("thread.gone", &asks[5]);
    wr("thread.other end writes", two, "abc");
    take("thread.later packet");
    see("thread.later", &asks[5]);
    shut(two);
    shut(one);
    CloseHandle(port);
}

static void ports(void) {
    HANDLE one = serving(0, 16);
    HANDLE two;
    HANDLE made;
    HANDLE event;
    BOOL ok;
    put("== port\r\n");
    made = CreateIoCompletionPort(one, NULL, 7, 1);
    port = made;
    accept("port.connect", &asks[0], one);
    take("port.connect early");
    two = client(N, READ_WRITE, ASYNC);
    SetLastError(MARK);
    made = CreateIoCompletionPort(two, port, 8, 0);
    say("port.client", made == port, GetLastError());
    end();
    take("port.connected");
    accept("port.connect already", &asks[0], one);
    take("port.connect already packet");
    writing("port.write", &asks[1], two, "abcdef");
    take("port.write packet");
    reading("port.read", &asks[2], one, 4);
    take("port.read packet");
    reading("port.read rest", &asks[2], one, 4);
    take("port.read rest packet");
    reading("port.read waits", &asks[2], one, 4);
    take("port.read waits early");
    writing("port.write for it", &asks[1], two, "xy");
    take("port.order first");
    take("port.order second");
    writing("port.big", &asks[3], two, DIGITS);
    reading("port.big read", &asks[2], one, 50);
    take("port.big first");
    take("port.big second");
    /* 下位のビットを立てたイベントは、通知を出さない。 */
    ready(&asks[4], one, 4);
    event = asks[4].over.event;
    asks[4].over.event = (HANDLE)((SIZE_T)event | 1u);
    SetLastError(MARK);
    ok = ReadFile(one, asks[4].data, 4, NULL, &asks[4].over);
    say("port.quiet read", ok, GetLastError());
    end();
    writing("port.quiet write", &asks[1], two, "q");
    see("port.quiet done", &asks[4]);
    take("port.quiet write packet");
    take("port.quiet nothing");
    asks[4].over.event = event;
    /* 取り消し・相手が閉じる・断り。 */
    reading("port.cancel", &asks[2], one, 4);
    CancelIo(one);
    take("port.cancelled");
    reading("port.gone", &asks[2], one, 4);
    shut(two);
    take("port.gone packet");
    reading("port.gone again", &asks[2], one, 4);
    take("port.gone again packet");
    writing("port.gone write", &asks[2], one, "abc");
    take("port.gone write packet");
    act("port.disconnect", DISCONNECT, one);
    /* すぐ済んだ通知を飛ばす。 */
    SetLastError(MARK);
    ok = SetFileCompletionNotificationModes(one, 3);
    say("port.skip", ok, GetLastError());
    end();
    accept("port.skip connect", &asks[0], one);
    two = client(N, READ_WRITE, 0);
    take("port.skip connected");
    writing("port.skip write", &asks[1], one, "abc");
    take("port.skip write packet");
    wr("port.skip other", two, "def");
    reading("port.skip read", &asks[2], one, 8);
    take("port.skip read packet");
    reading("port.skip waits", &asks[2], one, 8);
    wr("port.skip other", two, "ghi");
    see("port.skip waits done", &asks[2]);
    take("port.skip waits packet");
    act("plain.write of a bound end", FLUSH, two);
    /* 自分の端を閉じる。 */
    reading("port.own", &asks[2], one, 8);
    shut(one);
    take("port.own packet");
    shut(two);
    CloseHandle(port);
}

static HANDLE watched;

/* 端そのものの合図。 */
static void lit(const char *label) {
    put(label);
    field("handle", WaitForSingleObject(watched, 0) == WAIT_OBJECT_0);
    end();
}

/* 完了ポートに結んだ端の合図と、イベントの無い OVERLAPPED。 */
static void bound(void) {
    HANDLE one = serving(0, 16);
    HANDLE two = client(N, READ_WRITE, 0);
    HANDLE wrong;
    DWORD count;
    BOOL ok;
    put("== bound\r\n");
    watched = one;
    port = CreateIoCompletionPort(one, NULL, 7, 1);
    SetLastError(MARK);
    wrong = CreateIoCompletionPort(two, port, 8, 0);
    say("bound.sync", wrong != NULL, GetLastError());
    end();
    SetLastError(MARK);
    wrong = CreateIoCompletionPort(one, port, 8, 0);
    say("bound.twice", wrong != NULL, GetLastError());
    end();
    wr("bound.write", one, "abc");
    take("bound.write packet");
    lit(" handle");
    wr("bound.other end writes", two, "abcdef");
    rd("bound.read", one, 2);
    take("bound.read packet");
    lit(" handle");
    ready(&asks[1], one, 4);
    CloseHandle(asks[1].over.event);
    asks[1].over.event = NULL;
    ok = ReadFile(one, asks[1].data, 2, &count, &asks[1].over);
    say("bound.read without event", ok, GetLastError());
    end();
    lit(" handle");
    take("bound.read without event packet");
    ok = SetFileCompletionNotificationModes(one, 2);
    say("bound.skip handle", ok, 0);
    end();
    ok = ReadFile(one, asks[1].data, 1, &count, &asks[1].over);
    say("bound.read quiet", ok, GetLastError());
    end();
    lit(" handle");
    take("bound.read quiet packet");
    act("bound.connect", CONNECT, one);
    act("bound.disconnect", DISCONNECT, one);
    act("bound.connect waits", CONNECT, one);
    take("bound.nothing");
    shut(two);
    two = client(N, READ_WRITE, 0);
    take("bound.plain connect");
    /* 結んだ端のメッセージの読み残し。 */
    shut(two);
    shut(one);
    CloseHandle(port);
    one = serving(MESSAGE | READ_MESSAGE, 16);
    two = client(N, READ_WRITE, 0);
    port = CreateIoCompletionPort(one, NULL, 7, 1);
    wr("bound.message", two, "abcdef");
    reading("bound.short", &asks[2], one, 4);
    take("bound.short packet");
    SetFileCompletionNotificationModes(one, 1);
    reading("bound.shorter", &asks[2], one, 1);
    take("bound.shorter packet");
    reading("bound.rest", &asks[2], one, 1);
    take("bound.rest packet");
    trading("bound.trade", &asks[3], one, "q", 4);
    rd("bound.trade read", two, 4);
    wr("bound.trade write", two, "r");
    take("bound.trade packet");
    wr("bound.trade unread", two, "s");
    trading("bound.trade busy", &asks[3], one, "q", 4);
    take("bound.trade busy packet");
    shut(two);
    shut(one);
    CloseHandle(port);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ports();
    bound();
    threads();
    ExitProcess(42);
}
