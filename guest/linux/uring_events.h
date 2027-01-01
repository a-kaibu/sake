// io_uring の eventfd の登録の場面。process.c が uring_time.h の後に取り込む。

enum { REGISTER_EVENTFD = 4, UNREGISTER_EVENTFD = 5, EVENTFD_DISABLED = 1 };

static void ring_counted(sword counter) {
    u32 value[2] = { 0, 0 };
    number("counted", call3(CALL_READ, (word)counter, (word)value, 8));
    number("count", value[0]);
}

static void ring_nop_told(struct ring_view *ring, const char *what) {
    ring_now(what, ring, REQUEST(0), 1);
}

static void ring_events(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    sword counter = call3(CALL_EVENTFD, 0, 04000, 0);
    number("counter", counter >= 0);
    int held = (int)counter, bad = 999, ends[2];
    number("two", ring_register(ring.fd, REGISTER_EVENTFD, &held, 2));
    number("unreadable", ring_register(ring.fd, REGISTER_EVENTFD, (void *)16, 1));
    number("nobody", ring_register(ring.fd, REGISTER_EVENTFD, &bad, 1));
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("pipe", ring_register(ring.fd, REGISTER_EVENTFD, &ends[0], 1));
    number("nothing to remove", ring_register(ring.fd, UNREGISTER_EVENTFD, 0, 0));
    number("removed with argument", ring_register(ring.fd, UNREGISTER_EVENTFD, &held, 1));
    ring_nop_told(&ring, "before");
    number("register", ring_register(ring.fd, REGISTER_EVENTFD, &held, 1));
    number("register again", ring_register(ring.fd, REGISTER_EVENTFD, &held, 1));
    ring_counted(counter);
    ring_nop_told(&ring, "first");
    ring_counted(counter);
    ring_nop_told(&ring, "second");
    ring_nop_told(&ring, "third");
    ring_counted(counter);
    ring.rings[ring.cq[CQ_O_FLAGS] / 4] = EVENTFD_DISABLED;
    ring_nop_told(&ring, "disabled");
    ring_counted(counter);
    ring.rings[ring.cq[CQ_O_FLAGS] / 4] = 0;
    ring_counted(counter);
    // 待つ要求の答えが後で置かれても知らせる。
    ring_now("waiting", &ring, ring_poll_of(ends[0], WAIT_IN), 2);
    ring_counted(counter);
    ring_send(ends[1]);
    ring_drain(&ring);
    ring_counted(counter);
    // 記述子を閉じても、輪は知らせる先を持つ。
    sword other = call3(CALL_DUP, (word)counter, 0, 0);
    call3(CALL_CLOSE, (word)counter, 0, 0);
    ring_nop_told(&ring, "closed descriptor");
    ring_counted(other);
    number("unregister", ring_register(ring.fd, UNREGISTER_EVENTFD, 0, 0));
    ring_nop_told(&ring, "after");
    ring_counted(other);
    call3(CALL_CLOSE, (word)other, 0, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
