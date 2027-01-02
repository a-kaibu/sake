// MSG_WAITALL の受けの場面。process.c が uring_links.h の後に取り込む。

enum { WAIT_ALL = 0x100, DONT_WAIT_NOW = 0x40 };

static void ring_halves(sword fd, const char *first, const char *second) {
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_WRITE, (word)fd, (word)first, 2);
        ring_pause(20);
        call3(CALL_WRITE, (word)fd, (word)second, 2);
        leave(0);
    }
    reap(child);
}

static void ring_received(const char *name, sword got) {
    number(name, got);
    if (got > 0) ring_bytes("bytes");
}

// システムコールの recv。揃うか、終わりか、待たない指定まで受ける。
static void ring_wait_all_calls(void) {
    int ends[2];
    ring_pair(ends, 1);
    sword child = fork_process();
    if (child == 0) {
        ring_pause(20);
        call3(CALL_WRITE, (word)ends[0], (word) "ab", 2);
        ring_pause(20);
        call3(CALL_WRITE, (word)ends[0], (word) "cd", 2);
        leave(0);
    }
    ring_received("all", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, WAIT_ALL, 0));
    reap(child);
    ring_halves(ends[0], "ef", "gh");
    ring_received("queued", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, WAIT_ALL, 0));
    call3(CALL_WRITE, (word)ends[0], (word) "ij", 2);
    ring_received("not waiting", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, WAIT_ALL | DONT_WAIT_NOW, 0));
    call3(CALL_WRITE, (word)ends[0], (word) "kl", 2);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_received("ended", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, WAIT_ALL, 0));
    ring_received("after the end", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, WAIT_ALL, 0));
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void ring_wait_all_requests(struct ring_view *ring, u32 nonblocking) {
    int ends[2];
    ring_pair(ends, 1);
    if (nonblocking) call3(CALL_FCNTL, (word)ends[1], 4, 04000);
    struct ring_request asked = ring_flagged(ring_recv_of(ends[1], 4, WAIT_ALL), LINKED);
    ring_timed(ring, asked, 301);
    ring_timed(ring, ring_nothing_to_do(), 302);
    number("submitted", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    number("half", call3(CALL_WRITE, (word)ends[0], (word) "mn", 2));
    ring_drain(ring);
    number("other half", call3(CALL_WRITE, (word)ends[0], (word) "op", 2));
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_bytes("got");
    static struct { word base, length; } piece[2];
    static struct { word name, name_length, pieces, count, control, control_length, flags; } header;
    piece[0].base = (word)ring_buffer, piece[0].length = 3, piece[1].base = (word)ring_buffer + 3, piece[1].length = 3;
    header.pieces = (word)piece, header.count = 2;
    ring_timed(ring, REQUEST(OP_RECVMSG, .fd = ends[1], .address = (word)&header, .operation_flags = WAIT_ALL), 303);
    number("submitted", ring_enter(ring->fd, 1, 0, 0));
    number("two", call3(CALL_WRITE, (word)ends[0], (word) "qr", 2));
    ring_drain(ring);
    number("three", call3(CALL_WRITE, (word)ends[0], (word) "stu", 3));
    ring_drain(ring);
    number("rest", call3(CALL_WRITE, (word)ends[0], (word) "v", 1));
    number("waited", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_bytes("got");
    ring_timed(ring, ring_recv_of(ends[1], 4, WAIT_ALL), 304);
    number("submitted", ring_enter(ring->fd, 1, 0, 0));
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    number("waited", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void ring_wait_all(void) {
    struct ring_view ring;
    ring_wait_all_calls();
    ring_open_view(&ring, 8, 0);
    ring_wait_all_requests(&ring, 0);
    ring_wait_all_requests(&ring, 1);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

// 終わったスレッドの鎖は、起こされると全てが取り消される。
static void ring_chain_left(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    sword child = fork_process();
    if (child == 0) {
        ring_timed(ring, ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED), 311);
        ring_timed(ring, ring_nothing_to_do(), 312);
        ring_timed(ring, ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED | SKIPPED), 313);
        ring_timed(ring, ring_nothing_to_do(), 314);
        number("submitted", ring_enter(ring->fd, 4, 0, 0));
        leave(0);
    }
    reap(child);
    ring_pause(20);
    ring_drain(ring);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "k", 1));
    // (終わったスレッドの鎖の取り消しは後から順に置かれるので、時間でなく数で待つ)
    number("canceled", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

// 操作を残した要求も、起こされると取り消される。
static void ring_receive_left(struct ring_view *ring) {
    int ends[2];
    ring_pair(ends, 1);
    sword child = fork_process();
    if (child == 0) {
        ring_timed(ring, ring_recv_of(ends[1], 8, 0), 321);
        number("submitted", ring_enter(ring->fd, 1, 0, 0));
        leave(0);
    }
    reap(child);
    ring_pause(20);
    ring_drain(ring);
    number("write", call3(CALL_WRITE, (word)ends[0], (word) "k", 1));
    number("canceled", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    number("left for the next", call5(CALL_RECVFROM, (word)ends[1], (word)ring_buffer, 4, DONT_WAIT_NOW, 0));
    ring_shut(ends);
}

static void ring_chain_orphans(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_chain_left(&ring);
    ring_receive_left(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
