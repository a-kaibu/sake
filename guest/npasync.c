/*
 * 名前付きのパイプの非同期 (FILE_FLAG_OVERLAPPED) の端: つなぐ・読む・書く・往復の受け付けと済んだ結果、取り消し、
 * 相手が閉じた・切った時の結果、頼んだスレッドの終わり、端そのものの合図。
 */
#include "np.h"

IMPORT BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *count, BOOL wait);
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
    {
        Job *job = rd("plain.read waits", one, 8);
        wr("plain.late write", two, "z");
        later(job, "plain.read later");
    }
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
    CancelIoEx(one, NULL);
    reading("cancel.read some", &asks[0], one, 5);
    SetLastError(MARK);
    ok = CancelIo(two);
    say("cancel.write", ok, GetLastError());
    end();
    result("cancel.big done", &asks[3]);
    pk("cancel.left", one, 12);
    reading("cancel.read", &asks[0], one, 50);
    CancelIoEx(one, NULL);
    /* 一部を読まれた書き込みを取り消す。 */
    writing("part.big", &asks[3], two, DIGITS);
    reading("part.read", &asks[0], one, 5);
    SetLastError(MARK);
    ok = CancelIoEx(two, &asks[3].over);
    say("part.cancel", ok, GetLastError());
    end();
    result("part.big done", &asks[3]);
    pk("part.left", one, 12);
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
    see("own.write after read", &asks[1]);
    rd("own.other end reads", two, 60);
    shut(two);
}

static DWORD WINAPI asking(void *pipe) {
    reading("thread.read", &asks[0], (HANDLE)pipe, 4);
    return 0;
}

static void threads(void) {
    HANDLE one = serving(0, 16);
    HANDLE two = client(N, READ_WRITE, ASYNC);
    HANDLE thread;
    DWORD id;
    put("== threads\r\n");
    thread = CreateThread(NULL, 0, asking, one, 0, &id);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    result("thread.gone", &asks[0]);
    wr("thread.other end writes", two, "abc");
    reading("thread.left", &asks[1], one, 8);
    shut(two);
    shut(one);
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    connecting();
    transfers(0);
    transfers(MESSAGE | READ_MESSAGE);
    errors();
    threads();
    trades();
    signals(0);
    signals(ASYNC);
    ExitProcess(42);
}
