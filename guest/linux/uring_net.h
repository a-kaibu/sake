// io_uring のソケットと、待たないと終わらない読み書きの場面。process.c が uring_poll.h の後に取り込む。

enum { OP_SENDMSG = 9, OP_RECVMSG = 10, OP_ACCEPT = 13, OP_CONNECT = 16, OP_SEND = 26, OP_RECV = 27, OP_SHUTDOWN = 34 };
enum { MESSAGE_POLL_FIRST = 1, MESSAGE_DONT_WAIT = 0x40 };

static struct ring_request ring_recv_of(sword fd, u32 length, u32 flags) { return REQUEST(OP_RECV, .fd = fd, .address = (word)ring_buffer, .length = length, .operation_flags = flags); }

static struct ring_request ring_send_of(sword fd, const char *bytes, u32 length) { return REQUEST(OP_SEND, .fd = fd, .address = (word)bytes, .length = length); }

static void ring_pair(int *ends, word kind) { number("pair", call4(CALL_SOCKETPAIR, 1, kind, 0, (word)ends)); }

static void ring_streaming(struct ring_view *ring) {
    int ends[2];
    ring_pair(ends, 1);
    ring_now("send", ring, ring_send_of(ends[0], "hello", 5), 1);
    ring_now("recv", ring, ring_recv_of(ends[1], 5, 0), 2);
    ring_bytes("got");
    ring_now("recv waits", ring, ring_recv_of(ends[1], 8, 0), 3);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "ab", 2));
    ring_drain(ring);
    ring_bytes("got");
    ring_now("dont wait", ring, ring_recv_of(ends[1], 8, MESSAGE_DONT_WAIT), 4);
    // 記述子の O_NONBLOCK があっても、io_uring は待つ。
    call3(CALL_FCNTL, (word)ends[1], 4, 04000);
    ring_now("nonblocking descriptor", ring, ring_recv_of(ends[1], 8, 0), 5);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "c", 1));
    ring_drain(ring);
    ring_bytes("got");
    call3(CALL_FCNTL, (word)ends[1], 4, 0);
    struct ring_request first = ring_recv_of(ends[1], 1, 0);
    first.priority = MESSAGE_POLL_FIRST;
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "p", 1));
    ring_now("poll first", ring, first, 7);
    ring_bytes("got");
    // 同じものを待つ受け取りは、新しいものから受ける。
    struct ring_request newer = ring_recv_of(ends[1], 1, 0);
    newer.address = (word)ring_buffer + 8;
    ring_timed(ring, ring_recv_of(ends[1], 1, 0), 8);
    ring_timed(ring, newer, 9);
    number("two receives", ring_enter(ring->fd, 2, 0, 0));
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "1", 1));
    ring_drain(ring);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "2", 1));
    ring_drain(ring);
    ring_bytes("got");
    // 受け取りを待つ要求の後の送りは、同じ一括で先に答える。
    ring_timed(ring, ring_recv_of(ends[1], 1, 0), 10);
    ring_timed(ring, ring_send_of(ends[0], "m", 1), 11);
    number("sent in the same batch", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    ring_bytes("got");
    ring_now("to cancel", ring, ring_recv_of(ends[1], 8, 0), 12);
    ring_now("poll remove misses it", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 12), 13);
    ring_now("cancel it", ring, ring_cancel_of(12, -1, 0), 14);
    // 記述子を閉じても、待つ要求は開いたものを持つ。
    ring_now("held", ring, ring_recv_of(ends[1], 8, 0), 15);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    number("write to the held", call3(CALL_WRITE, (word)ends[0], (word) "z", 1));
    ring_drain(ring);
    ring_bytes("got");
    ring_now("reader gone", ring, ring_send_of(ends[0], "x", 1), 16);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_pair(ends, 1);
    ring_now("until closed", ring, ring_recv_of(ends[1], 8, 0), 17);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_drain(ring);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_pair(ends, 1);
    ring_now("until shut down", ring, ring_recv_of(ends[1], 8, 0), 18);
    // shutdown は、Linux では後から終わる。
    ring_timed(ring, REQUEST(OP_SHUTDOWN, .fd = ends[0], .length = 1), 19);
    number("shutdown", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
    ring_pair(ends, 2);
    ring_now("datagram", ring, ring_send_of(ends[0], "abc", 3), 20);
    ring_now("datagram received", ring, ring_recv_of(ends[1], 2, 0), 21);
    ring_bytes("got");
    ring_shut(ends);
}

static void ring_messages(struct ring_view *ring) {
    int ends[2], pipes[2];
    ring_pair(ends, 1);
    static struct { word base, length; } piece;
    static struct { word name, name_length, pieces, count, control, control_length, flags; } header;
    piece.base = (word)ring_buffer, piece.length = 8;
    header.pieces = (word)&piece, header.count = 1;
    ring_now("recvmsg waits", ring, REQUEST(OP_RECVMSG, .fd = ends[1], .address = (word)&header), 30);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "msg", 3));
    ring_drain(ring);
    ring_bytes("got");
    piece.base = (word) "out", piece.length = 3;
    ring_now("sendmsg", ring, REQUEST(OP_SENDMSG, .fd = ends[0], .address = (word)&header), 31);
    piece.base = (word)ring_buffer, piece.length = 3;
    ring_now("recvmsg", ring, REQUEST(OP_RECVMSG, .fd = ends[1], .address = (word)&header), 32);
    ring_bytes("got");
    ring_shut(ends);
    ring_pipe(pipes);
    ring_now("send on a pipe", ring, ring_send_of(pipes[1], "x", 1), 33);
    ring_now("recv on a pipe", ring, ring_recv_of(pipes[0], 1, 0), 34);
    ring_now("accept on a pipe", ring, REQUEST(OP_ACCEPT, .fd = pipes[0]), 35);
    ring_after("shutdown on a pipe", ring, REQUEST(OP_SHUTDOWN, .fd = pipes[0]), 36);
    ring_now("send closed", ring, ring_send_of(999, "x", 1), 37);
    // 空のパイプの読みと、一杯のパイプの書き込みは、後で終わる。
    ring_now("empty pipe", ring, REQUEST(OP_READ, .fd = pipes[0], .address = (word)ring_buffer, .length = 4), 38);
    number("write", call3(CALL_WRITE, (word)pipes[1], (word) "late", 4));
    ring_drain(ring);
    ring_bytes("got");
    static char page[4096];
    for (int i = 0; i < 16; i++) call3(CALL_WRITE, (word)pipes[1], (word)page, sizeof page);
    ring_now("full pipe", ring, REQUEST(OP_WRITE, .fd = pipes[1], .address = (word) "w", .length = 1), 39);
    number("read", call3(CALL_READ, (word)pipes[0], (word)page, sizeof page));
    ring_drain(ring);
    ring_shut(pipes);
    struct ring_request asked = ring_recv_of(0, 1, 0);
    asked.offset = 1;
    ring_now("recv offset", ring, asked, 40);
    asked = ring_recv_of(0, 1, 0);
    asked.priority = 8;
    ring_now("recv priority", ring, asked, 41);
    asked.priority = 2;
    ring_now("recv multishot without buffers", ring, asked, 42);
    asked = ring_send_of(0, "x", 1);
    asked.priority = 2;
    ring_now("send priority", ring, asked, 43);
    ring_now("accept length", ring, REQUEST(OP_ACCEPT, .fd = 0, .length = 1), 44);
    ring_now("accept flags", ring, REQUEST(OP_ACCEPT, .fd = 0, .operation_flags = 1), 45);
    ring_now("connect flags", ring, REQUEST(OP_CONNECT, .fd = 0, .operation_flags = 1), 46);
    ring_now("shutdown offset", ring, REQUEST(OP_SHUTDOWN, .fd = 0, .offset = 1), 47);
}

static void ring_listening(struct ring_view *ring) {
    static const char local[] = "\1\0\0ring_net";
    word length = sizeof local - 1;
    sword server = call3(CALL_SOCKET, 1, 1, 0), client = call3(CALL_SOCKET, 1, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)local, length));
    ring_now("not listening", ring, REQUEST(OP_ACCEPT, .fd = server), 50);
    ring_now("nobody", ring, REQUEST(OP_CONNECT, .fd = client, .address = (word)local, .offset = (int)length), 51);
    number("listen", call3(CALL_LISTEN, (word)server, 4, 0));
    ring_now("accept waits", ring, REQUEST(OP_ACCEPT, .fd = server), 52);
    ring_now("connect", ring, REQUEST(OP_CONNECT, .fd = client, .address = (word)local, .offset = (int)length), 53);
    ring_now("connect again", ring, REQUEST(OP_CONNECT, .fd = client, .address = (word)local, .offset = (int)length), 54);
    ring_now("connect nowhere", ring, REQUEST(OP_CONNECT, .fd = client, .address = 8, .offset = (int)length), 55);
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)server, 0, 0);
    static unsigned char where[16] = {2, 0, 0, 0, 127, 0, 0, 1};
    static unsigned size = 16;
    server = call3(CALL_SOCKET, 2, 1, 0), client = call3(CALL_SOCKET, 2, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)where, 16));
    number("name", call3(CALL_GETSOCKNAME, (word)server, (word)where, (word)&size));
    number("listen", call3(CALL_LISTEN, (word)server, 4, 0));
    ring_now("accept tcp", ring, REQUEST(OP_ACCEPT, .fd = server), 56);
    ring_timed(ring, REQUEST(OP_CONNECT, .fd = client, .address = (word)where, .offset = 16), 57);
    number("connect tcp", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    ring_drain(ring);
    // 一番小さい空いた番号が、受け付けた側。
    sword accepted = call3(CALL_SOCKET, 1, 1, 0) - 1;
    call3(CALL_CLOSE, (word)accepted + 1, 0, 0);
    ring_now("two bytes", ring, ring_send_of(client, "tc", 2), 58);
    ring_now("one of them", ring, ring_recv_of(accepted, 1, 0), 59);
    ring_now("the other", ring, ring_recv_of(accepted, 1, 0), 60);
    ring_bytes("got");
    call3(CALL_CLOSE, (word)accepted, 0, 0);
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)server, 0, 0);
}

// 要求を出したスレッドが終われば、待つ要求は取り消される。
static void ring_left(struct ring_view *ring) {
    int ends[2];
    ring_pair(ends, 1);
    sword child = fork_process();
    if (child == 0) {
        ring_timed(ring, ring_recv_of(ends[1], 8, 0), 70);
        ring_timed(ring, ring_poll_of(ends[1], WAIT_IN), 71);
        number("submitted", ring_enter(ring->fd, 2, 0, 0));
        leave(0);
    }
    reap(child);
    ring_pause(20);
    ring_drain(ring);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "k", 1));
    ring_pause(20);
    ring_drain(ring);
    ring_shut(ends);
}

static void ring_orphans(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_left(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_sockets(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_streaming(&ring);
    ring_messages(&ring);
    ring_listening(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
