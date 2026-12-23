/*
 * 名前付きのパイプのつながりの段階: 待っている・つながった・相手が閉じた・切った、の時の全ての関数の答えと、待っている呼び出し。
 */
#include "np.h"

#define N "\\\\.\\pipe\\sake.state"

/* 端 `pipe` に、書く・覗く・つなぐの順に頼む。読むのは中身がある時だけ。 */
static void each(const char *label, HANDLE pipe, BOOL reads) {
    put(label);
    put("\r\n");
    pk(" peek", pipe, 8);
    if (reads) {
        rd(" read", pipe, 8);
        rd(" read none", pipe, 0);
    }
    wr(" write", pipe, "xy");
    wr(" write none", pipe, "");
}

static void questions(const char *label, HANDLE pipe) {
    state(label, pipe);
    mode("  set nowait", pipe, NOWAIT);
    mode("  set wait", pipe, 0);
    mode("  set message", pipe, READ_MESSAGE);
}

static void server_states(DWORD way) {
    HANDLE one = server(N, DUPLEX, way, 1, 64);
    HANDLE two;
    Job *job;
    put(way == 0 ? "== bytes\r\n" : "== messages\r\n");
    each("listening", one, TRUE);
    questions("listening.state", one);
    act("listening.flush", FLUSH, one);
    two = client(N, READ_WRITE, 0);
    act("connected.connect", CONNECT, one);
    act("connected.connect again", CONNECT, one);
    act("connected.client connect", CONNECT, two);
    act("connected.client disconnect", DISCONNECT, two);
    act("connected.flush", FLUSH, one);
    pk("connected.peek", one, 8);
    wr("connected.server write", one, "12345");
    wr("connected.client write", two, "678");
    pk("connected.server peek", one, 8);
    pk("connected.client peek", two, 2);
    rd("connected.server read", one, 8);
    rd("connected.client read", two, 2);
    rd("connected.client read rest", two, 8);
    wr("closing.client write", two, "left");
    wr("closing.server write", one, "lost");
    shut(two);
    act("closing.connect", CONNECT, one);
    questions("closing.state", one);
    pk("closing.peek", one, 2);
    rd("closing.read none", one, 0);
    rd("closing.read", one, 2);
    rd("closing.read rest", one, 8);
    each("closed", one, TRUE);
    act("closed.flush", FLUSH, one);
    act("closed.connect", CONNECT, one);
    client(N, READ_WRITE, 0);
    act("closed.disconnect", DISCONNECT, one);
    each("disconnected", one, TRUE);
    questions("disconnected.state", one);
    act("disconnected.flush", FLUSH, one);
    act("disconnected.disconnect", DISCONNECT, one);
    client(N, READ_WRITE, 0);
    job = act("again.connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(job, "again.connected");
    wr("cut.server write", one, "unread");
    wr("cut.client write", two, "also");
    act("cut.disconnect", DISCONNECT, one);
    each("cut.client", two, TRUE);
    questions("cut.client state", two);
    act("cut.client flush", FLUSH, two);
    act("cut.client disconnect", DISCONNECT, two);
    act("cut.client connect", CONNECT, two);
    /* 切られた相手が残っていても、次の相手とつながる。 */
    job = act("next.connect", CONNECT, one);
    shut(client(N, READ_WRITE, 0));
    later(job, "next.connected");
    act("next.disconnect", DISCONNECT, one);
    shut(two);
    /* つなぐのを待つ間に相手が来て、すぐ閉じる。 */
    job = act("brief.connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    wr("brief.write", two, "bye");
    shut(two);
    later(job, "brief.connected");
    rd("brief.read", one, 8);
    rd("brief.end", one, 8);
    act("brief.disconnect", DISCONNECT, one);
    shut(one);
    /* サーバーの端が先に閉じる。 */
    one = server(N, DUPLEX, way, 1, 64);
    two = client(N, READ_WRITE, 0);
    wr("server gone.write", one, "last");
    shut(one);
    questions("server gone.state", two);
    mode("server gone.bytes", two, 0);
    pk("server gone.peek", two, 8);
    wr("server gone.client write", two, "z");
    rd("server gone.read", two, 8);
    each("server gone.end", two, TRUE);
    act("server gone.flush", FLUSH, two);
    shut(two);
}

/* 待っている呼び出しと、解ける出来事。 */
static void blocked(void) {
    HANDLE one = server(N, DUPLEX, 0, 1, 16);
    HANDLE two = client(N, READ_WRITE, 0);
    Job *job;
    Job *other;
    put("== waiting\r\n");
    job = rd("read", one, 8);
    wr("read.other end writes", two, "abc");
    later(job, "read.done");
    job = rd("read", one, 8);
    wr("read.nothing", two, "");
    later(job, "read.after nothing");
    if (job->thread != NULL) {
        wr("read.something", two, "d");
        later(job, "read.done");
    }
    job = rd("read none", one, 0);
    if (job->thread != NULL) {
        wr("read none.something", two, "ef");
        later(job, "read none.done");
    }
    pk("read none.peek", one, 8);
    if (job->thread == NULL) {
        wr("read none.more", two, "g");
    }
    rd("read none.rest", one, 8);
    job = rd("read", one, 8);
    shut(two);
    later(job, "read.other end closed");
    act("disconnect", DISCONNECT, one);
    job = act("connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(job, "connect.done");
    /* 相手の端の読みは、サーバーが切れば解ける。 */
    job = rd("client read", two, 8);
    act("client read.server disconnects", DISCONNECT, one);
    later(job, "client read.done");
    shut(two);
    job = act("connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(job, "connect.done");
    /* 置ける量を超える書き込み。 */
    wrn("write.fits", two, "0123456789abcdef", 16);
    job = wrn("write.full", two, "ghij", 4);
    pk("write.full peek", one, 12);
    rd("write.full read some", one, 2);
    later(job, "write.full still");
    rd("write.full read more", one, 2);
    later(job, "write.full done");
    pk("write.after peek", one, 12);
    rd("write.after read", one, 100);
    job = wrn("write.big", two, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
    pk("write.big peek", one, 12);
    rd("write.big read", one, 10);
    later(job, "write.big still");
    rd("write.big read more", one, 10);
    later(job, "write.big nearly");
    rd("write.big read last", one, 100);
    if (job->thread != NULL) {
        later(job, "write.big done");
    }
    rd("write.big rest", one, job->thread == NULL ? 0 : 100);
    /* 読みが先に待っていれば、置ける量を使わない。 */
    job = fresh(READ, one);
    job->len = 30;
    start(job, "direct.read");
    if (job->thread != NULL) {
        other = wrn("direct.write", two, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
        later(job, "direct.read done");
        if (other->thread != NULL) {
            later(other, "direct.write still");
        }
        rd("direct.rest", one, 100);
        if (other->thread != NULL) {
            later(other, "direct.write done");
        }
    }
    /* 流しきるのを待つ。 */
    wr("flush.write", two, "abc");
    job = act("flush", FLUSH, two);
    rd("flush.read some", one, 1);
    later(job, "flush.still");
    rd("flush.read all", one, 8);
    later(job, "flush.done");
    wr("flush.write", two, "abc");
    job = act("flush", FLUSH, two);
    shut(one);
    later(job, "flush.other end closed");
    shut(two);
    one = server(N, DUPLEX, 0, 1, 16);
    two = client(N, READ_WRITE, 0);
    wr("cut.write", two, "abc");
    job = act("cut.flush", FLUSH, two);
    act("cut.disconnect", DISCONNECT, one);
    later(job, "cut.flush done");
    shut(two);
    job = act("connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(job, "connect.done");
    job = wrn("cut.big", two, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
    act("cut.big disconnect", DISCONNECT, one);
    later(job, "cut.big done");
    shut(two);
    job = act("connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(job, "connect.done");
    job = wrn("gone.big", two, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
    shut(one);
    later(job, "gone.big done");
    shut(two);
    /* 書く側が大きな書き込みの途中で閉じることは無い (同期の端は待つ)。サーバーの書きも同じ。 */
    one = server(N, DUPLEX, 0, 1, 16);
    two = client(N, READ_WRITE, 0);
    job = wrn("server.big", one, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
    rd("server.big read", two, 36);
    later(job, "server.big done");
    /* 同じ端の読みが待つ間の、同じ端の他の呼び出し。 */
    job = rd("same.read", one, 8);
    other = pk("same.peek", one, 8);
    wr("same.other end writes", two, "q");
    later(job, "same.read done");
    if (other->thread != NULL) {
        later(other, "same.peek done");
    }
    job = rd("same.read", one, 8);
    if (job->thread != NULL) {
        other = wr("same.write", one, "r");
        wr("same.other end writes", two, "s");
        later(job, "same.read done");
        if (other->thread != NULL) {
            later(other, "same.write done");
        }
    }
    shut(one);
    shut(two);
}

/* 置いたものの後ろで待つ書き込みは、相手が閉じるか切るときにどう済むか。 */
static void behind(void) {
    DWORD i;
    put("== behind\r\n");
    for (i = 0; i < 4u; i++) {
        HANDLE one = server(N, DUPLEX, 0, 1, 16);
        HANDLE two = client(N, READ_WRITE, 0);
        BOOL big = i >= 2u;
        Job *job;
        wrn("behind.write", two, "0123456789", 10);
        job = wrn("behind.full", two, "abcdefghijklmnopqrstuvwxyz", big ? 26 : 8);
        if (i % 2u == 0) {
            shut(one);
        } else {
            act("behind.disconnect", DISCONNECT, one);
        }
        later(job, "behind.done");
        if (i % 2u != 0) {
            shut(one);
        }
        shut(two);
    }
}

/* 待たない設定 (PIPE_NOWAIT)。 */
static void nowait(DWORD way) {
    HANDLE one = server(N, DUPLEX, way | NOWAIT, 1, 16);
    HANDLE two;
    put(way == 0 ? "== nowait bytes\r\n" : "== nowait messages\r\n");
    act("nowait.connect", CONNECT, one);
    act("nowait.connect again", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    act("nowait.connected", CONNECT, one);
    state("nowait.server", one);
    state("nowait.client", two);
    rd("nowait.read", one, 8);
    rd("nowait.read none", one, 0);
    mode("nowait.client mode", two, NOWAIT);
    wrn("nowait.write", two, "0123456789", 10);
    wrn("nowait.write over", two, "ABCDEFGHIJ", 10);
    wrn("nowait.write one", two, "K", 1);
    pk("nowait.peek", one, 12);
    rd("nowait.read some", one, 4);
    wrn("nowait.write again", two, "LMNOPQRS", 8);
    rd("nowait.read rest", one, 100);
    rd("nowait.read rest", one, 100);
    rd("nowait.read rest", one, 100);
    wrn("nowait.write big", two, "0123456789abcdefghijklmnopqrstuvwxyz", 36);
    rd("nowait.read big", one, 100);
    shut(two);
    rd("nowait.closed read", one, 8);
    wr("nowait.closed write", one, "x");
    act("nowait.closed connect", CONNECT, one);
    act("nowait.disconnect", DISCONNECT, one);
    client(N, READ_WRITE, 0);
    act("nowait.disconnected connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    act("nowait.disconnected connected", CONNECT, one);
    mode("nowait.back", one, 0);
    shut(two);
    shut(one);
}

/* 向きが一つのパイプ。 */
static void one_way(DWORD way) {
    HANDLE one = server(N, way, 0, 1, 16);
    HANDLE two = client(N, (way == 1 ? GENERIC_WRITE : GENERIC_READ) , 0);
    HANDLE reads = way == 1 ? one : two;
    HANDLE writes = way == 1 ? two : one;
    put(way == 1 ? "== inbound\r\n" : "== outbound\r\n");
    wr("way.write", writes, "abc");
    wr("way.wrong write", reads, "abc");
    pk("way.peek", reads, 8);
    pk("way.wrong peek", writes, 8);
    rd("way.wrong read", writes, 8);
    act("way.wrong flush", FLUSH, reads);
    rd("way.read", reads, 8);
    act("way.flush", FLUSH, writes);
    trade("way.transact", writes, "abc", 3);
    state("way.server", one);
    state("way.client", two);
    mode("way.mode reader", reads, NOWAIT);
    mode("way.mode writer", writes, NOWAIT);
    act("way.disconnect", DISCONNECT, one);
    shut(one);
    shut(two);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    server_states(0);
    server_states(MESSAGE | READ_MESSAGE);
    blocked();
    behind();
    nowait(0);
    nowait(MESSAGE | READ_MESSAGE);
    one_way(1);
    one_way(2);
    ExitProcess(42);
}
