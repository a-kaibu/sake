// io_uring の epoll の登録の要求の場面。process.c が uring_open.h の後に取り込む。

enum { OP_EPOLL_CTL = 29, EPOLL_ADDS = 1, EPOLL_DELETES = 2, EPOLL_MODIFIES = 3 };

// `struct epoll_event`。x86 は詰めた 12 バイト。
struct ring_event {
    u32 events;
#ifdef __aarch64__
    u32 padding;
#endif
    unsigned long long data;
} __attribute__((packed));

static struct ring_event ring_watched;

static struct ring_request ring_epoll_of(sword epoll, u32 operation, sword fd, const void *event) {
    return REQUEST(OP_EPOLL_CTL, .fd = epoll, .offset = (int)fd, .address = (word)event, .length = operation);
}

static void ring_harvest(const char *name, sword epoll) {
    static struct ring_event records[4];
#ifdef __aarch64__
    sword count = call6(CALL_EPOLL_PWAIT, (word)epoll, (word)records, 4, 0, 0, 8);
#else
    sword count = call4(CALL_EPOLL_WAIT, (word)epoll, (word)records, 4, 0);
#endif
    number(name, count);
    for (sword at = 0; at < count; at++) {
        number(" data", (sword)records[at].data);
        number(" events", records[at].events);
    }
}

static void ring_epoll_changes(struct ring_view *ring) {
    sword epoll = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    int ends[2];
    ring_pipe(ends);
    ring_watched.events = WAIT_IN;
    ring_watched.data = 7;
    ring_one("add", ring, ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched));
    ring_harvest("nothing yet", epoll);
    ring_send(ends[1]);
    ring_harvest("readable", epoll);
    ring_one("add again", ring, ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched));
    ring_watched.data = 8;
    ring_one("modify", ring, ring_epoll_of(epoll, EPOLL_MODIFIES, ends[0], &ring_watched));
    ring_harvest("modified", epoll);
    ring_one("delete", ring, ring_epoll_of(epoll, EPOLL_DELETES, ends[0], 0));
    ring_harvest("deleted", epoll);
    ring_one("delete again", ring, ring_epoll_of(epoll, EPOLL_DELETES, ends[0], 0));
    ring_one("modify missing", ring, ring_epoll_of(epoll, EPOLL_MODIFIES, ends[0], &ring_watched));
    ring_one("event nowhere", ring, ring_epoll_of(epoll, EPOLL_ADDS, ends[0], (const void *)8));
    ring_one("unknown operation nowhere", ring, ring_epoll_of(epoll, 9, ends[0], (const void *)8));
    ring_one("unknown operation", ring, ring_epoll_of(epoll, 9, ends[0], &ring_watched));
    ring_one("bad epoll", ring, ring_epoll_of(999, EPOLL_ADDS, ends[0], &ring_watched));
    ring_one("not an epoll", ring, ring_epoll_of(ends[1], EPOLL_ADDS, ends[0], &ring_watched));
    ring_one("bad descriptor", ring, ring_epoll_of(epoll, EPOLL_ADDS, 999, &ring_watched));
    ring_one("itself", ring, ring_epoll_of(epoll, EPOLL_ADDS, epoll, &ring_watched));
    sword file = opened_at("/dev/shm", 0);
    ring_one("directory", ring, ring_epoll_of(epoll, EPOLL_ADDS, file, &ring_watched));
    struct ring_request asked = ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched);
    asked.buffer_index = 1;
    ring_one("buffer index", ring, asked);
    asked = ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched);
    asked.file_index = 1;
    ring_one("splice", ring, asked);
    asked = ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched);
    asked.priority = 1;
    ring_one("priority", ring, asked);
    // 事象は受け付けで読む。失敗は鎖の後ろを取り消す。
    int waited[2];
    ring_pipe(waited);
    struct ring_request chained[2] = {ring_flagged(ring_read_from(waited[0], 1), LINKED), ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched)};
    ring_watched.data = 11;
    ring_chain("add after a read", ring, chained, 2, 0, 31);
    ring_watched.data = 12;
    ring_send(waited[1]);
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_harvest("added", epoll);
    chained[0] = ring_flagged(ring_epoll_of(epoll, EPOLL_ADDS, ends[0], &ring_watched), LINKED);
    chained[1] = ring_nothing_to_do();
    ring_chain("failed add", ring, chained, 2, 2, 41);
    ring_shut(waited);
    ring_shut(ends);
    call3(CALL_CLOSE, (word)file, 0, 0);
    call3(CALL_CLOSE, (word)epoll, 0, 0);
}

static void ring_epoll_control(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_epoll_changes(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
