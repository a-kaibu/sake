// 輪の記述子を poll と epoll で待つ場面。process.c が uring_names.h の後に取り込む。

static void ring_nop(struct ring_view *ring) {
    struct ring_request asked = ring_nothing_to_do();
    ring_put(ring, &asked);
    number("submitted", ring_enter(ring->fd, 1, 0, 0));
}

static void ring_watching(sword epoll, struct ring_view *ring, u32 events) {
    ring_watched.events = events;
    ring_watched.data = 21;
    number("watch", call4(CALL_EPOLL_CTL, (word)epoll, EPOLL_ADDS, (word)ring->fd, (word)&ring_watched));
}

static void ring_unwatched(sword epoll, struct ring_view *ring) { number("unwatch", call4(CALL_EPOLL_CTL, (word)epoll, EPOLL_DELETES, (word)ring->fd, 0)); }

static void ring_blocking(const char *name, sword epoll) {
    static struct ring_event record[1];
    number(name, six(CALL_EPOLL_PWAIT, (word)epoll, (word)record, 1, (word)-1, 0, 8));
    number(" events", record[0].events);
}

// 答えがあれば読め、要求の列に空きがあれば書ける。
static void ring_polled_states(struct ring_view *ring) {
    number("empty", polled(ring->fd));
    ring_nop(ring);
    number("answered", polled(ring->fd));
    ring_drain(ring);
    number("consumed", polled(ring->fd));
    struct ring_request asked = ring_nothing_to_do();
    ring_put(ring, &asked);
    ring_put(ring, &asked);
    number("full", polled(ring->fd));
    number("submitted", ring_enter(ring->fd, 2, 2, RING_GETEVENTS));
    number("full answers", polled(ring->fd));
    ring_drain(ring);
}

static void ring_epoll_levels(struct ring_view *ring) {
    sword epoll = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    ring_watching(epoll, ring, WAIT_IN);
    ring_harvest("nothing", epoll);
    ring_nop(ring);
    ring_harvest("level", epoll);
    ring_harvest("level again", epoll);
    ring_drain(ring);
    ring_harvest("drained", epoll);
    number("epoll readable", polled(epoll));
    ring_nop(ring);
    number("epoll readable", polled(epoll));
    ring_drain(ring);
    ring_unwatched(epoll, ring);
    ring_watching(epoll, ring, WAIT_OUT);
    ring_harvest("writable", epoll);
    ring_unwatched(epoll, ring);
    ring_watching(epoll, ring, WAIT_IN | 1u << 31);
    ring_nop(ring);
    ring_harvest("edge", epoll);
    ring_harvest("edge again", epoll);
    ring_nop(ring);
    ring_harvest("edge after another", epoll);
    ring_drain(ring);
    call3(CALL_CLOSE, (word)epoll, 0, 0);
}

// 待っている間に終わる要求が、輪を待つものを起こす。
static void ring_epoll_wakes(struct ring_view *ring) {
    sword epoll = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    ring_watching(epoll, ring, WAIT_IN);
    ring_timed(ring, ring_timeout_of(&ring_tick, 0, 0), 81);
    number("timer", ring_enter(ring->fd, 1, 0, 0));
    ring_blocking("woken by a timer", epoll);
    ring_drain(ring);
    ring_timed(ring, ring_timeout_of(&ring_tick, 0, 0), 82);
    number("timer", ring_enter(ring->fd, 1, 0, 0));
    number("woken poll", readable((int)ring->fd, 5000));
    ring_drain(ring);
    int ends[2];
    ring_pipe(ends);
    sword child = fork_process();
    if (child == 0) {
        ring_pause(20);
        ring_send(ends[1]);
        leave(0);
    }
    ring_timed(ring, ring_read_from(ends[0], 1), 83);
    number("read", ring_enter(ring->fd, 1, 0, 0));
    ring_blocking("woken by a pipe", epoll);
    ring_drain(ring);
    reap(child);
    ring_shut(ends);
    call3(CALL_CLOSE, (word)epoll, 0, 0);
}

static void ring_descriptor_waits(void) {
    struct ring_view ring;
    ring_open_view(&ring, 2, 0);
    ring_polled_states(&ring);
    ring_epoll_levels(&ring);
    ring_epoll_wakes(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
