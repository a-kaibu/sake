/*
 * 名前付きのパイプのメッセージ: 区切り、読み残し、読み方の設定、往復 (TransactNamedPipe)、端の設定。
 */
#include "np.h"

#define N "\\\\.\\pipe\\sake.message"
#define DIGITS "0123456789abcdefghijklmnopqrstuvwxyz"

static void messages(void) {
    HANDLE one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    HANDLE two = client(N, READ_WRITE, 0);
    Job *job;
    put("== messages\r\n");
    state("made.server", one);
    state("made.client", two);
    wr("two.write", two, "hello");
    wr("two.write", two, "my world");
    pk("two.peek", one, 12);
    pk("two.peek short", one, 2);
    pk("two.peek none", one, 0);
    rd("two.read short", one, 2);
    pk("two.peek rest", one, 12);
    rd("two.read rest", one, 12);
    rd("two.read none", one, 0);
    rd("two.read exact", one, 8);
    pk("two.peek empty", one, 8);
    wr("empty.write", two, "");
    pk("empty.peek", one, 8);
    wr("empty.write", two, "a");
    pk("empty.peek", one, 8);
    rd("empty.read", one, 8);
    pk("empty.peek after", one, 8);
    rd("empty.read next", one, 8);
    /* 相手が閉じた後の、読み残しのあるメッセージ。 */
    wr("left.write", one, "abcdef");
    wr("left.write", one, "gh");
    rd("left.client reads bytes", two, 3);
    mode("left.client messages", two, READ_MESSAGE);
    pk("left.client peek", two, 2);
    rd("left.client read", two, 2);
    mode("left.client bytes", two, 0);
    rd("left.client reads across", two, 12);
    wr("across.write", one, "ij");
    wr("across.write", one, "");
    wr("across.write", one, "kl");
    pk("across.peek", two, 12);
    pk("across.peek short", two, 1);
    rd("across.read", two, 12);
    pk("across.peek after", two, 12);
    mode("across.messages", two, READ_MESSAGE);
    /* 置ける量を超えるメッセージ。 */
    job = wrn("big.write", two, DIGITS DIGITS, 72);
    pk("big.peek", one, 12);
    rd("big.read some", one, 10);
    if (job->thread != NULL) {
        later(job, "big.write still");
    }
    rd("big.read rest", one, 100);
    if (job->thread != NULL) {
        later(job, "big.write done");
    }
    wrn("fill.write", two, DIGITS, 36);
    job = wrn("fill.write more", two, DIGITS, 36);
    pk("fill.peek", one, 0);
    rd("fill.read some", one, 9);
    if (job->thread != NULL) {
        later(job, "fill.still");
    }
    rd("fill.read first", one, 100);
    if (job->thread != NULL) {
        later(job, "fill.done");
    }
    rd("fill.read second", one, 100);
    /* 待っている読みより長いメッセージ。 */
    job = rd("short.read", one, 3);
    wr("short.write", two, "abcdef");
    later(job, "short.read done");
    pk("short.peek", one, 8);
    rd("short.read rest", one, 8);
    job = rd("none.read", one, 0);
    if (job->thread != NULL) {
        wr("none.write", two, "abc");
        later(job, "none.read done");
        rd("none.rest", one, 8);
    }
    /* 閉じる前に書いたメッセージは残る。 */
    wr("close.write", two, "one");
    wr("close.write", two, "");
    wr("close.write", two, "two");
    shut(two);
    pk("close.peek", one, 8);
    rd("close.read", one, 1);
    rd("close.read", one, 8);
    rd("close.read", one, 8);
    rd("close.read", one, 8);
    rd("close.read", one, 8);
    shut(one);
}

/* バイトのパイプに、メッセージの読み方は選べない。 */
static void modes(void) {
    static const DWORD values[] = {0, 1, 2, 3, 4, 8, 0x100u};
    HANDLE one = server(N, DUPLEX, 0, 1, 64);
    HANDLE two = client(N, READ_WRITE, 0);
    DWORD i;
    DWORD number;
    BOOL ok;
    put("== modes\r\n");
    for (i = 0; i < sizeof values / sizeof *values; i++) {
        put_dec(values[i]);
        put(" ");
        mode("bytes.set", two, values[i]);
        state(" client", two);
    }
    shut(one);
    shut(two);
    one = server(N, DUPLEX, MESSAGE, 1, 64);
    two = client(N, READ_WRITE, 0);
    for (i = 0; i < sizeof values / sizeof *values; i++) {
        put_dec(values[i]);
        put(" ");
        mode("messages.set", two, values[i]);
        state(" client", two);
    }
    state("messages.server", one);
    SetLastError(MARK);
    ok = SetNamedPipeHandleState(two, NULL, NULL, NULL);
    say("set.nothing", ok, GetLastError());
    end();
    number = 10;
    SetLastError(MARK);
    ok = SetNamedPipeHandleState(two, NULL, &number, NULL);
    say("set.local collect", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = SetNamedPipeHandleState(two, NULL, NULL, &number);
    say("set.local timeout", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateA(two, NULL, NULL, &number, NULL, NULL, 0);
    say("get.local collect", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateA(two, NULL, NULL, NULL, &number, NULL, 0);
    say("get.local timeout", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateA(two, NULL, NULL, NULL, NULL, NULL, 0);
    say("get.nothing", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = GetNamedPipeInfo(two, NULL, NULL, NULL, NULL);
    say("info.nothing", ok, GetLastError());
    end();
    shut(one);
    shut(two);
    /* 拒む順。 */
    one = server(N, DUPLEX, 0, 1, 64);
    two = client(N, GENERIC_READ, 0);
    mode("order.unknown bit and rights", two, 8);
    mode("order.unknown bit and handle", NULL, 8);
    mode("order.message and rights", two, READ_MESSAGE);
    act("order.disconnect", DISCONNECT, one);
    mode("order.unknown bit and cut", two, 8);
    mode("order.rights and cut", two, 0);
    wr("order.write and cut", two, "a");
    trade("order.transact and cut", two, "a", 4);
    shut(two);
    two = NULL;
    trade("order.transact listening", one, "a", 4);
    shut(one);
}

static void trades(void) {
    HANDLE one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    HANDLE two = client(N, READ_WRITE, 0);
    Job *job;
    put("== trades\r\n");
    trade("bytes mode.trade", two, "abc", 8);
    pk("bytes mode.peek", one, 8);
    mode("trade.messages", two, READ_MESSAGE);
    job = trade("trade", two, "abc", 8);
    rd("trade.server read", one, 8);
    wr("trade.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "trade.done");
    }
    job = trade("trade short", two, "abc", 2);
    rd("trade short.server read", one, 8);
    wr("trade short.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "trade short.done");
    }
    rd("trade short.rest", two, 8);
    /* 読んでいない返事があると断る。 */
    wr("trade.unread", one, "old");
    trade("trade.with unread", two, "abc", 8);
    pk("trade.with unread peek", one, 8);
    rd("trade.old", two, 8);
    /* サーバーからの往復と、空の往復。 */
    job = trade("trade server", one, "q", 8);
    rd("trade server.client read", two, 8);
    wr("trade server.client write", two, "r");
    if (job->thread != NULL) {
        later(job, "trade server.done");
    }
    job = trade("trade none", two, "", 8);
    pk("trade none.peek", one, 8);
    wr("trade none.server write", one, "s");
    if (job->thread != NULL) {
        later(job, "trade none.done");
    }
    rd("trade none.server read", one, 8);
    mode("trade.nowait", two, READ_MESSAGE | NOWAIT);
    job = trade("trade.nowait trade", two, "abc", 8);
    pk("trade.nowait peek", one, 8);
    rd("trade.nowait server read", one, 8);
    wr("trade.nowait server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "trade.nowait done");
    }
    wrn("trade.nowait fill", two, DIGITS, 36);
    job = trade("trade.nowait full", two, DIGITS, 8);
    pk("trade.nowait full peek", one, 8);
    rd("trade.nowait full read", one, 100);
    rd("trade.nowait full read trade", one, 100);
    wr("trade.nowait full server write", one, "yes");
    if (job->thread != NULL) {
        later(job, "trade.nowait full done");
    }
    mode("trade.wait", two, READ_MESSAGE);
    job = trade("trade closed", two, "abc", 8);
    shut(one);
    if (job->thread != NULL) {
        later(job, "trade closed.done");
    }
    trade("trade closed.again", two, "abc", 8);
    shut(two);
    one = server(N, DUPLEX, 0, 1, 64);
    trade("trade listening", one, "abc", 8);
    two = client(N, READ_WRITE, 0);
    trade("trade bytes", two, "abc", 8);
    shut(one);
    shut(two);
}

/* パイプの端でないハンドルと、集める数と時間 (他の計算機の端だけのもの)。 */
static void others(void) {
    HANDLE wrong[5];
    HANDLE one;
    DWORD number = 10;
    DWORD i;
    BOOL ok;
    wrong[0] = NULL;
    wrong[1] = CreateEventA(NULL, TRUE, FALSE, NULL);
    wrong[2] = CreateFileA("sake_np.tmp", READ_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wrong[3] = INVALID_HANDLE_VALUE;
    wrong[4] = CreateFileA("NUL", READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    put("== others\r\n");
    for (i = 0; i < 5u; i++) {
        put_dec(i);
        put(" ");
        act("wrong.connect", CONNECT, wrong[i]);
        act("wrong.disconnect", DISCONNECT, wrong[i]);
        state("wrong.info", wrong[i]);
        mode("wrong.mode", wrong[i], 0);
        trade("wrong.transact", wrong[i], "abc", 3);
        SetLastError(MARK);
        ok = SetNamedPipeHandleState(wrong[i], NULL, &number, NULL);
        say("wrong.collect", ok, GetLastError());
        end();
        SetLastError(MARK);
        ok = SetNamedPipeHandleState(wrong[i], NULL, NULL, NULL);
        say("wrong.nothing", ok, GetLastError());
        end();
    }
    CloseHandle(wrong[1]);
    CloseHandle(wrong[2]);
    CloseHandle(wrong[4]);
    DeleteFileA("sake_np.tmp");
    one = server(N, DUPLEX, 0, 1, 64);
    SetLastError(MARK);
    ok = SetNamedPipeHandleState(one, NULL, &number, NULL);
    say("server.collect", ok, GetLastError());
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateA(one, NULL, NULL, NULL, &number, NULL, 0);
    say("server.timeout", ok, GetLastError());
    end();
    shut(one);
}

/* 待つ端を、読まれていないものを書いたまま、待たなくする。 */
static void busy(void) {
    HANDLE one = server(N, DUPLEX, 0, 1, 64);
    HANDLE two = client(N, READ_WRITE, 0);
    put("== busy\r\n");
    wr("busy.write", two, "abc");
    mode("busy.nowait", two, NOWAIT);
    mode("busy.wait", two, 0);
    mode("busy.other end nowait", one, NOWAIT);
    rd("busy.read", one, 8);
    mode("busy.read nowait", two, NOWAIT);
    wr("busy.write", two, "abc");
    mode("busy.nowait again", two, NOWAIT);
    mode("busy.back", two, 0);
    shut(two);
    shut(one);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    messages();
    modes();
    trades();
    others();
    busy();
    ExitProcess(42);
}
