// io_uring の使えるのを待つ要求と取り消しの場面。process.c が uring_time.h の後に取り込む。

enum { OP_POLL_ADD = 6, OP_POLL_REMOVE = 7, OP_CANCEL = 14 };
enum { POLL_UPDATE_EVENTS = 2, POLL_UPDATE_DATA = 4 };
enum { CANCEL_ALL = 1, CANCEL_FD = 2, CANCEL_ANY = 4, CANCEL_FIXED = 8, CANCEL_DATA = 16, CANCEL_OP = 32 };
enum { WAIT_IN = 1, WAIT_PRI = 2, WAIT_OUT = 4 };
enum { RING_PIDFD_OPEN = 434 };

static struct ring_request ring_poll_of(sword fd, u32 events) { return REQUEST(OP_POLL_ADD, .fd = fd, .operation_flags = events); }

static struct ring_request ring_cancel_of(u32 target, sword fd, u32 flags) { return REQUEST(OP_CANCEL, .fd = fd, .address = target, .operation_flags = flags); }

static void ring_send(sword fd) { call3(CALL_WRITE, (word)fd, (word) "x", 1); }

static void ring_pipe(int *ends) { call3(CALL_PIPE, (word)ends, 0, 0); }

static void ring_shut(int *ends) {
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void ring_readiness(struct ring_view *ring) {
    int ends[2];
    char byte;
    ring_pipe(ends);
    ring_now("writable", ring, ring_poll_of(ends[1], WAIT_OUT), 1);
    ring_now("writable of both", ring, ring_poll_of(ends[1], WAIT_OUT | WAIT_IN), 2);
    ring_now("not yet", ring, ring_poll_of(ends[0], WAIT_IN), 3);
    ring_send(ends[1]);
    ring_drain(ring);
    call3(CALL_READ, (word)ends[0], (word)&byte, 1);
    ring_now("waiting for nothing", ring, ring_poll_of(ends[0], 0), 4);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_drain(ring);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_pipe(ends);
    ring_now("reader", ring, ring_poll_of(ends[1], 0), 5);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_drain(ring);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_now("closed", ring, ring_poll_of(999, WAIT_IN), 6);
    sword file = opened_at("/dev/shm/ring_poll", 01102);
    ring_now("file", ring, ring_poll_of(file, WAIT_IN | WAIT_OUT | WAIT_PRI), 7);
    ring_now("file waiting for nothing", ring, ring_poll_of(file, 0), 8);
    ring_now("normal and band", ring, ring_poll_of(file, 0x40 | 0x80 | 0x100), 9);
    call3(CALL_CLOSE, (word)file, 0, 0);
    struct ring_request asked = ring_poll_of(0, WAIT_IN);
    asked.offset = 1;
    ring_now("poll offset", ring, asked, 10);
    asked = ring_poll_of(0, WAIT_IN);
    asked.address = 1;
    ring_now("poll address", ring, asked, 11);
    asked = ring_poll_of(0, WAIT_IN);
    asked.length = 16;
    ring_now("poll length", ring, asked, 12);
    // 記述子を閉じても、待つ要求は開いたものを持つ。
    ring_pipe(ends);
    ring_now("held", ring, ring_poll_of(ends[0], WAIT_IN), 13);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    number("write to the held", call3(CALL_WRITE, (word)ends[1], (word) "z", 1));
    ring_drain(ring);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    // 同じものを待つ要求は、新しいものから起きる。
    ring_pipe(ends);
    ring_timed(ring, ring_poll_of(ends[0], WAIT_IN), 14);
    ring_timed(ring, ring_poll_of(ends[0], WAIT_IN), 15);
    number("two on one", ring_enter(ring->fd, 2, 0, 0));
    ring_send(ends[1]);
    ring_drain(ring);
    ring_shut(ends);
    ring_pipe(ends);
    ring_timed(ring, ring_poll_of(ends[0], WAIT_IN), 16);
    ring_timed(ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word) "m", .length = 1), 17);
    number("written in the same batch", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    ring_shut(ends);
    ring_now("own ring", ring, ring_poll_of(ring->fd, WAIT_IN), 18);
    ring_now("something else", ring, REQUEST(0), 19);
    ring_pipe(ends);
    ring_timed(ring, ring_poll_of(ends[0], WAIT_IN), 20);
    sword child = fork_process();
    if (child == 0) {
        ring_pause(20);
        ring_send(ends[1]);
        leave(0);
    }
    number("woken by another", ring_enter(ring->fd, 1, 1, RING_GETEVENTS));
    ring_drain(ring);
    reap(child);
    ring_shut(ends);
}

static void ring_cancels(struct ring_view *ring) {
    int ends[2], other[2];
    ring_pipe(ends);
    ring_pipe(other);
    ring_now("to remove", ring, ring_poll_of(ends[0], WAIT_IN), 30);
    ring_now("remove poll", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 30), 31);
    ring_now("remove gone", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 30), 32);
    ring_now("remove with offset", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 30, .offset = 5), 33);
    ring_now("remove with events", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 30, .operation_flags = 1), 34);
    ring_now("remove with length", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 30, .length = 1), 35);
    ring_now("to update", ring, ring_poll_of(ends[0], 0), 36);
    ring_now("update", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 36, .offset = 37, .length = POLL_UPDATE_EVENTS | POLL_UPDATE_DATA, .operation_flags = WAIT_IN), 38);
    ring_send(ends[1]);
    ring_drain(ring);
    char byte;
    call3(CALL_READ, (word)ends[0], (word)&byte, 1);
    ring_now("a timeout", ring, ring_timeout_of(&ring_hour, 0, 0), 40);
    ring_now("poll remove misses a timeout", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 40), 41);
    ring_now("cancel the timeout", ring, ring_cancel_of(40, -1, 0), 42);
    ring_now("cancel nothing", ring, ring_cancel_of(40, -1, 0), 43);
    ring_now("same one", ring, ring_poll_of(ends[0], WAIT_IN), 44);
    ring_now("same two", ring, ring_poll_of(ends[0], WAIT_IN), 44);
    ring_now("cancel one of them", ring, ring_cancel_of(44, -1, 0), 45);
    ring_now("cancel the other", ring, ring_cancel_of(44, -1, 0), 46);
    ring_now("all one", ring, ring_poll_of(ends[0], WAIT_IN), 47);
    ring_now("all two", ring, ring_timeout_of(&ring_hour, 0, 0), 47);
    ring_now("cancel all", ring, ring_cancel_of(47, -1, CANCEL_ALL), 48);
    ring_now("any", ring, ring_poll_of(ends[0], WAIT_IN), 49);
    ring_now("cancel any", ring, ring_cancel_of(0, -1, CANCEL_ANY), 50);
    ring_now("cancel any of none", ring, ring_cancel_of(0, -1, CANCEL_ANY), 51);
    ring_now("by descriptor", ring, ring_poll_of(ends[0], WAIT_IN), 52);
    ring_now("by other descriptor", ring, ring_poll_of(other[0], WAIT_IN), 53);
    ring_now("cancel by descriptor", ring, ring_cancel_of(0, other[0], CANCEL_FD), 54);
    ring_now("cancel by descriptor again", ring, ring_cancel_of(0, other[0], CANCEL_FD), 55);
    ring_now("cancel by wrong data", ring, ring_cancel_of(99, ends[0], CANCEL_FD | CANCEL_DATA), 56);
    ring_now("cancel by descriptor all", ring, ring_cancel_of(0, ends[0], CANCEL_FD | CANCEL_ALL), 57);
    ring_now("cancel closed descriptor", ring, ring_cancel_of(0, 999, CANCEL_FD), 58);
    ring_now("cancel registered", ring, ring_cancel_of(0, ends[0], CANCEL_FD | CANCEL_FIXED), 59);
    ring_now("by operation", ring, ring_poll_of(ends[0], WAIT_IN), 60);
    ring_now("by operation timeout", ring, ring_timeout_of(&ring_hour, 0, 0), 61);
    struct ring_request asked = ring_cancel_of(0, -1, CANCEL_OP);
    asked.length = OP_TIMEOUT;
    ring_now("cancel timeouts", ring, asked, 62);
    asked.length = OP_POLL_ADD;
    ring_now("cancel polls", ring, asked, 63);
    asked = ring_cancel_of(99, -1, 0);
    asked.offset = 5;
    ring_now("cancel offset", ring, asked, 64);
    ring_now("cancel unknown flag", ring, ring_cancel_of(99, -1, 1 << 6), 65);
    ring_now("cancel any descriptor", ring, ring_cancel_of(99, -1, CANCEL_ANY | CANCEL_FD), 66);
    ring_shut(ends);
    ring_shut(other);
}

// プロセスを指す記述子は、相手が終わると読める。
static void ring_process(struct ring_view *ring) {
    int ends[2];
    char byte;
    ring_pipe(ends);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_READ, (word)ends[0], (word)&byte, 1);
        leave(0);
    }
    sword watched = call3(RING_PIDFD_OPEN, (word)child, 0, 0);
    ring_now("running process", ring, ring_poll_of(watched, WAIT_IN), 40);
    ring_send(ends[1]);
    reap(child);
    ring_drain(ring);
    call3(CALL_CLOSE, (word)watched, 0, 0);
    ring_shut(ends);
}

static void ring_polls(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_readiness(&ring);
    ring_cancels(&ring);
    ring_process(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
