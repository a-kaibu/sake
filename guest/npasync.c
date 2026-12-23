/*
 * 名前付きのパイプの非同期 (FILE_FLAG_OVERLAPPED) の端: つなぐ・読む・書く・往復の受け付けと済んだ結果、取り消し、
 * 相手が閉じた・切った時の結果、完了ポートへの通知、CreateFile で作る端。
 */
#include "np.h"

IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *count, DWORD *key, OVERLAPPED **overlapped, DWORD milliseconds);
IMPORT BOOL WINAPI SetFileCompletionNotificationModes(HANDLE file, unsigned char flags);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI CancelIo(HANDLE file);
IMPORT BOOL WINAPI CancelIoEx(HANDLE file, OVERLAPPED *overlapped);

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

/* 済んだ結果を、待たずに受け取る。 */
static void result(const char *label, Ask *ask) {
    DWORD count = 0x5555u;
    BOOL ok;
    SetLastError(MARK);
    ok = GetOverlappedResult(ask->pipe, &ask->over, &count, FALSE);
    say(label, ok, GetLastError());
    field("count", count);
    end();
    see(" fields", ask);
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

static void connecting(void) {
    HANDLE one = serving(0, 16);
    HANDLE two;
    BOOL ok;
    put("== connect\r\n");
    see("handle.made", (ready(&asks[0], one, 0), &asks[0]));
    accept("connect", &asks[0], one);
    accept("connect.second", &asks[1], one);
    result("connect.not yet", &asks[0]);
    reading("connect.read listening", &asks[2], one, 8);
    writing("connect.write listening", &asks[2], one, "abc");
    two = client(N, READ_WRITE, 0);
    result("connect.done", &asks[0]);
    result("connect.second done", &asks[1]);
    accept("connect.already", &asks[1], one);
    shut(two);
    accept("connect.closed", &asks[1], one);
    act("connect.disconnect", DISCONNECT, one);
    accept("connect.cancel", &asks[0], one);
    SetLastError(MARK);
    ok = CancelIo(one);
    say("connect.cancelled", ok, GetLastError());
    end();
    result("connect.cancel done", &asks[0]);
    accept("connect.cut", &asks[0], one);
    act("connect.cut disconnect", DISCONNECT, one);
    result("connect.cut done", &asks[0]);
    accept("connect.shut", &asks[0], one);
    shut(one);
    see("connect.shut done", &asks[0]);
    /* 待つ設定の無い端は、受け付けずに答える。 */
    one = serving(NOWAIT, 16);
    accept("connect.nowait", &asks[0], one);
    two = client(N, READ_WRITE, 0);
    accept("connect.nowait connected", &asks[0], one);
    reading("connect.nowait read", &asks[1], one, 8);
    shut(two);
    shut(one);
    /* OVERLAPPED を渡さない呼び出し。 */
    one = serving(0, 16);
    act("plain.connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    act("plain.connected", CONNECT, one);
    wr("plain.other end writes", two, "abc");
    rd("plain.read", one, 8);
    wr("plain.write", one, "de");
    rd("plain.other end reads", two, 8);
    shut(two);
    shut(one);
}

static void transfers(DWORD how) {
    HANDLE one = serving(how, 16);
    HANDLE two = client(N, READ_WRITE, ASYNC);
    DWORD i;
    BOOL ok;
    put(how == 0 ? "== transfer bytes\r\n" : "== transfer messages\r\n");
    if (how != 0) {
        mode("client messages", two, READ_MESSAGE);
    }
    wr("write.first", two, "abcdef");
    reading("read.ready", &asks[0], one, 4);
    result("read.ready result", &asks[0]);
    reading("read.rest", &asks[0], one, 8);
    reading("read.wait", &asks[0], one, 4);
    reading("read.wait second", &asks[1], one, 4);
    pk("read.peek", one, 4);
    writing("write.six", &asks[2], two, "ABCDEF");
    result("read.wait done", &asks[0]);
    result("read.wait second done", &asks[1]);
    if (asks[1].over.internal == 0x103u) {
        writing("write.more", &asks[2], two, "GH");
        result("read.wait second done", &asks[1]);
    }
    /* 置ける量を超える書き込み。 */
    writing("write.full", &asks[3], two, "0123456789abcdef");
    writing("write.over", &asks[4], two, "ghi");
    writing("write.over more", &asks[5], two, "jkl");
    reading("write.over read", &asks[0], one, 2);
    result("write.over still", &asks[4]);
    reading("write.over read", &asks[0], one, 2);
    result("write.over then", &asks[4]);
    result("write.over more then", &asks[5]);
    for (i = 0; i < 5u; i++) {
        pk("write.over peek", one, 0);
        reading("write.over read", &asks[0], one, 50);
        if (asks[0].over.internal == 0x103u) {
            break;
        }
    }
    result("write.over done", &asks[4]);
    result("write.over more done", &asks[5]);
    /* 待っている読みを、一つだけ、また全て取り消す。 */
    reading("cancel.second", &asks[1], one, 4);
    SetLastError(MARK);
    ok = CancelIoEx(one, &asks[1].over);
    say("cancel.one", ok, GetLastError());
    end();
    result("cancel.first left", &asks[0]);
    result("cancel.second done", &asks[1]);
    SetLastError(MARK);
    ok = CancelIoEx(one, NULL);
    say("cancel.all", ok, GetLastError());
    end();
    result("cancel.first done", &asks[0]);
    SetLastError(MARK);
    ok = CancelIoEx(one, NULL);
    say("cancel.none", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = CancelIo(one);
    say("cancel.none", ok, GetLastError());
    end();
    writing("cancel.big", &asks[3], two, DIGITS);
    SetLastError(MARK);
    ok = CancelIo(two);
    say("cancel.write", ok, GetLastError());
    end();
    result("cancel.big done", &asks[3]);
    pk("cancel.left", one, 12);
    reading("cancel.read", &asks[0], one, 50);
    writing("cancel.big", &asks[3], two, DIGITS);
    reading("cancel.read some", &asks[0], one, 5);
    SetLastError(MARK);
    ok = CancelIo(two);
    say("cancel.write", ok, GetLastError());
    end();
    result("cancel.big done", &asks[3]);
    pk("cancel.left", one, 12);
    reading("cancel.read", &asks[0], one, 50);
    /* 0 バイト。 */
    reading("none.read", &asks[0], one, 0);
    writing("none.write", &asks[2], two, "");
    result("none.read done", &asks[0]);
    writing("none.write some", &asks[2], two, "xyz");
    result("none.read done", &asks[0]);
    reading("none.rest", &asks[1], one, 8);
    CancelIoEx(one, NULL);
    /* 待っている間に相手が閉じる。 */
    reading("gone.read", &asks[0], one, 4);
    writing("gone.write", &asks[1], one, DIGITS);
    shut(two);
    result("gone.read done", &asks[0]);
    result("gone.write done", &asks[1]);
    reading("gone.read again", &asks[0], one, 4);
    writing("gone.write again", &asks[1], one, "abc");
    act("gone.disconnect", DISCONNECT, one);
    reading("cut.read alone", &asks[0], one, 4);
    accept("cut.connect", &asks[0], one);
    two = client(N, READ_WRITE, ASYNC);
    result("cut.connected", &asks[0]);
    /* 待っている間に切る。両方の端の待ちが解ける。 */
    reading("cut.server read", &asks[0], one, 4);
    writing("cut.server write", &asks[1], one, DIGITS);
    reading("cut.client read", &asks[2], two, 50);
    reading("cut.client read more", &asks[3], two, 4);
    act("cut.disconnect", DISCONNECT, one);
    result("cut.server read done", &asks[0]);
    result("cut.server write done", &asks[1]);
    result("cut.client read done", &asks[2]);
    result("cut.client read more done", &asks[3]);
    shut(two);
    /* 自分の端を閉じる。 */
    accept("own.connect", &asks[0], one);
    two = client(N, READ_WRITE, ASYNC);
    reading("own.read", &asks[0], one, 4);
    writing("own.write", &asks[1], one, DIGITS);
    shut(one);
    see("own.read done", &asks[0]);
    see("own.write done", &asks[1]);
    rd("own.other end reads", two, 60);
    rd("own.other end reads", two, 60);
    shut(two);
}

static void errors(void) {
    HANDLE one = serving(0, 16);
    HANDLE two = client(N, READ_WRITE, ASYNC);
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL);
    DWORD count;
    BOOL ok;
    put("== edges\r\n");
    ready(&asks[0], one, 4);
    asks[0].over.offset = 5;
    asks[0].over.offset_high = 7;
    count = 0x5555u;
    ok = ReadFile(one, asks[0].data, 4, &count, &asks[0].over);
    told("offset.read", ok, count, &asks[0]);
    CancelIoEx(one, NULL);
    ready(&asks[0], one, 4);
    asks[0].over.offset_high = 0xFFFFFFFFu;
    ok = ReadFile(one, asks[0].data, 4, &count, &asks[0].over);
    told("offset.negative", ok, count, &asks[0]);
    ready(&asks[0], one, 4);
    CloseHandle(asks[0].over.event);
    asks[0].over.event = (HANDLE)0x7777u;
    SetLastError(MARK);
    ok = ReadFile(one, asks[0].data, 4, NULL, &asks[0].over);
    say("event.bad read", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = ConnectNamedPipe(one, &asks[0].over);
    say("event.bad connect", ok, GetLastError());
    end();
    asks[0].over.event = NULL;
    /* イベントを渡さなければ、端そのものが合図になる。 */
    ready(&asks[0], one, 4);
    CloseHandle(asks[0].over.event);
    asks[0].over.event = NULL;
    SetLastError(MARK);
    ok = ReadFile(one, asks[0].data, 4, NULL, &asks[0].over);
    say("event.none", ok, GetLastError());
    end();
    see(" at once", &asks[0]);
    wr("event.none write", two, "abcdef");
    see("event.none done", &asks[0]);
    SetLastError(MARK);
    ok = GetOverlappedResult(one, &asks[0].over, &count, TRUE);
    say("event.none result", ok, GetLastError());
    field("count", count);
    end();
    /* 触れない置き場。 */
    ready(&asks[1], one, 0);
    ok = ReadFile(one, (void *)0x10u, 4, NULL, &asks[1].over);
    told("buffer.read", ok, 0x5555u, &asks[1]);
    ready(&asks[1], one, 0);
    ok = WriteFile(one, (void *)0x10u, 4, NULL, &asks[1].over);
    told("buffer.write", ok, 0x5555u, &asks[1]);
    pk("buffer.left", one, 8);
    shut(one);
    shut(two);
    /* 非同期でない端に OVERLAPPED を渡す。 */
    one = server(N, DUPLEX, 0, 1, 16);
    two = client(N, READ_WRITE, 0);
    accept("sync.connect", &asks[1], one);
    wr("sync.other end writes", two, "abc");
    reading("sync.read", &asks[1], one, 8);
    writing("sync.write", &asks[1], one, "de");
    ready(&asks[1], one, 0);
    see("sync.handle", &asks[1]);
    shut(two);
    reading("sync.closed read", &asks[1], one, 8);
    writing("sync.closed write", &asks[1], one, "de");
    act("sync.disconnect", DISCONNECT, one);
    reading("sync.cut read", &asks[1], one, 8);
    shut(one);
    CloseHandle(event);
}

static void trades(void) {
    HANDLE one = serving(MESSAGE | READ_MESSAGE, 64);
    HANDLE two = client(N, READ_WRITE, ASYNC);
    put("== trades\r\n");
    mode("trade.messages", two, READ_MESSAGE);
    trading("trade", &asks[0], two, "abc", 8);
    reading("trade.server read", &asks[1], one, 8);
    writing("trade.server write", &asks[2], one, "answer");
    result("trade.done", &asks[0]);
    trading("trade.short", &asks[0], two, "abc", 2);
    reading("trade.server read", &asks[1], one, 8);
    writing("trade.server write", &asks[2], one, "answer");
    result("trade.short done", &asks[0]);
    trading("trade.unread", &asks[0], two, "abc", 8);
    reading("trade.rest", &asks[1], two, 8);
    reading("trade.server waits", &asks[1], one, 8);
    trading("trade.with a waiting read", &asks[0], two, "abc", 8);
    result("trade.server got", &asks[1]);
    reading("trade.two reads", &asks[3], two, 8);
    trading("trade.second", &asks[4], two, "def", 8);
    writing("trade.server write", &asks[2], one, "one");
    writing("trade.server write", &asks[5], one, "two");
    result("trade.first done", &asks[0]);
    result("trade.read done", &asks[3]);
    result("trade.second done", &asks[4]);
    shut(one);
    result("trade.closed", &asks[4]);
    shut(two);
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

static void signals(DWORD flags) {
    HANDLE one = server(N, DUPLEX | flags, 0, 1, 16);
    HANDLE two;
    DWORD count;
    DWORD number = 0;
    BOOL ok;
    put(flags == 0 ? "== signals sync\r\n" : "== signals async\r\n");
    watched = one;
    lit("made");
    rd("lit.read listening", one, 4);
    lit(" after");
    act("lit.flush", FLUSH, one);
    lit(" after");
    state("lit.state", one);
    lit(" after");
    mode("lit.mode", one, 0);
    lit(" after");
    two = client(N, READ_WRITE, flags);
    lit("lit.client opened");
    act("lit.connect", CONNECT, one);
    lit(" after");
    wr("lit.write", one, "abc");
    lit(" after");
    wr("lit.other end writes", two, "defghi");
    lit(" after");
    rd("lit.read", one, 2);
    lit(" after");
    pk("lit.peek", one, 4);
    lit(" after");
    SetLastError(MARK);
    number = GetFileSize(one, NULL);
    say("lit.size", (BOOL)number, GetLastError());
    end();
    lit(" after");
    SetLastError(MARK);
    ok = ReadFile(one, (void *)0x10u, 4, &count, NULL);
    say("lit.bad buffer", ok, GetLastError());
    end();
    lit(" after");
    reading("lit.read with event", &asks[0], one, 1);
    lit(" after");
    ready(&asks[1], one, 4);
    {
        HANDLE event = asks[1].over.event;
        asks[1].over.event = NULL;
        ok = WriteFile(one, "xy", 2, &count, &asks[1].over);
        say("lit.write without event", ok, GetLastError());
        end();
        lit(" after");
        asks[1].over.event = event;
    }
    rd("lit.rest", one, 8);
    lit(" after");
    shut(two);
    lit("lit.closed");
    rd("lit.read closed", one, 8);
    lit(" after");
    act("lit.disconnect", DISCONNECT, one);
    lit(" after");
    shut(one);
    if (flags != 0) {
        /* イベントの無い待ちと、その間の他の呼び出し。 */
        one = server(N, DUPLEX | flags, 0, 1, 16);
        watched = one;
        SetLastError(MARK);
        ready(&asks[1], one, 0);
        CloseHandle(asks[1].over.event);
        asks[1].over.event = NULL;
        ok = ConnectNamedPipe(one, &asks[1].over);
        say("lit.connect waits", ok, GetLastError());
        end();
        lit(" after");
        two = client(N, READ_WRITE, flags);
        lit("lit.connected");
        reading("lit.read waits", &asks[0], one, 4);
        lit(" after");
        wr("lit.other end writes", two, "abcdefgh");
        lit(" after");
        ready(&asks[1], one, 4);
        CloseHandle(asks[1].over.event);
        asks[1].over.event = NULL;
        ok = ReadFile(one, asks[1].data, 4, &count, &asks[1].over);
        say("lit.read ready", ok, GetLastError());
        end();
        lit(" after");
        ok = ReadFile(one, asks[1].data, 4, &count, &asks[1].over);
        say("lit.read waits", ok, GetLastError());
        end();
        lit(" after");
        CancelIo(one);
        lit("lit.cancelled");
        shut(two);
        shut(one);
    }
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
    connecting();
    transfers(0);
    transfers(MESSAGE | READ_MESSAGE);
    errors();
    trades();
    ports();
    signals(0);
    signals(ASYNC);
    bound();
    ExitProcess(42);
}
