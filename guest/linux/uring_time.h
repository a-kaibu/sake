// io_uring の時間切れと待ちの場面。process.c が uring.h の後に取り込む。出力は時間の長さに左右されない事実だけにする。

enum { OP_TIMEOUT = 11, OP_TIMEOUT_REMOVE = 12 };
enum { TIME_ABSOLUTE = 1, TIME_UPDATE = 2, TIME_BOOT = 4, TIME_REAL = 8, TIME_SUCCEEDS = 32 };
enum { RING_EXTENDED = 8, CALL_CLOCK = 
#ifdef __aarch64__
    113, CALL_SETITIMER = 103
#elif defined(__x86_64__)
    228, CALL_SETITIMER = 38
#else
    265, CALL_SETITIMER = 104
#endif
};

// `struct __kernel_timespec`。
struct ring_time { long long seconds, nanos; };
// `struct io_uring_getevents_arg`。
struct ring_wait_argument { unsigned long long mask; u32 length, pad; unsigned long long time; };

static const struct ring_time ring_short = {0, 20000000}, ring_long_wait = {0, 40000000}, ring_hour = {3600, 0}, ring_nothing = {0, 0};
static const struct ring_time ring_negative = {-1, 0}, ring_before = {0, -5};

static word ring_wait_size __asm__("ring_wait_size") __attribute__((used)) = 24;

static sword ring_enter_with(sword fd, word submit, word wait, word flags, const void *argument) {
#ifndef __i386__
    return call6(CALL_RING_ENTER, (word)fd, submit, wait, flags, (word)argument, ring_wait_size);
#else
    sword result;
    __asm__ volatile("push %%ebp\n mov ring_wait_size, %%ebp\n int $0x80\n pop %%ebp" : "=a"(result) : "0"(CALL_RING_ENTER), "b"(fd), "c"(submit), "d"(wait), "S"(flags), "D"(argument) : "memory");
    return result;
#endif
}

// 要求の番号を `data` にして出す。
static void ring_timed(struct ring_view *ring, struct ring_request asked, u32 data) {
    u32 slot = ring_word(ring, ring->sq[O_TAIL]) & (ring->sq_entries - 1);
    ring_put(ring, &asked);
    ring->entries[slot * 16 + 8] = data;
}

static struct ring_request ring_timeout_of(const struct ring_time *time, u32 count, u32 flags) {
    return REQUEST(OP_TIMEOUT, .fd = -1, .offset = (int)count, .address = (word)time, .length = 1, .operation_flags = flags);
}

static struct ring_request ring_removal(u32 target) { return REQUEST(OP_TIMEOUT_REMOVE, .fd = -1, .address = target); }

static struct ring_request ring_update(u32 target, const struct ring_time *time, u32 flags) {
    return REQUEST(OP_TIMEOUT_REMOVE, .fd = -1, .offset = (int)(word)time, .address = target, .operation_flags = TIME_UPDATE | flags);
}

// 出して、待たずに答えを読む。
static void ring_now(const char *name, struct ring_view *ring, struct ring_request asked, u32 data) {
    ring_timed(ring, asked, data);
    number(name, ring_enter(ring->fd, 1, 0, 0));
    ring_drain(ring);
}

// 出して、答えを一つ待つ。
static void ring_after(const char *name, struct ring_view *ring, struct ring_request asked, u32 data) {
    ring_timed(ring, asked, data);
    number(name, ring_enter(ring->fd, 1, 1, RING_GETEVENTS));
    ring_drain(ring);
}

static void ring_time_checks(struct ring_view *ring) {
    ring_after("short", ring, ring_timeout_of(&ring_short, 0, 0), 1);
    ring_after("zero", ring, ring_timeout_of(&ring_nothing, 0, 0), 2);
    ring_now("negative", ring, ring_timeout_of(&ring_negative, 0, 0), 3);
    struct ring_request asked = ring_timeout_of(&ring_short, 0, 0);
    asked.length = 0;
    ring_now("no time", ring, asked, 4);
    ring_now("time nowhere", ring, ring_timeout_of((void *)8, 0, 0), 5);
    ring_now("unknown flag", ring, ring_timeout_of(&ring_short, 0, 1 << 7), 6);
    ring_now("two clocks", ring, ring_timeout_of(&ring_short, 0, TIME_BOOT | TIME_REAL), 7);
    ring_after("past", ring, ring_timeout_of(&ring_short, 0, TIME_ABSOLUTE), 8);
    ring_after("past real", ring, ring_timeout_of(&ring_short, 0, TIME_ABSOLUTE | TIME_REAL), 9);
    ring_after("boot", ring, ring_timeout_of(&ring_short, 0, TIME_BOOT), 10);
    ring_after("success", ring, ring_timeout_of(&ring_nothing, 0, TIME_SUCCEEDS), 11);
    asked = ring_timeout_of(&ring_nothing, 0, 0);
    asked.fd = 12345;
    ring_after("descriptor ignored", ring, asked, 12);
    asked.flags = ENTRY_SKIP;
    ring_after("skipped success only", ring, asked, 13);
}

static void ring_counts(struct ring_view *ring) {
    ring_timed(ring, ring_timeout_of(&ring_hour, 1, 0), 20);
    ring_timed(ring, REQUEST(0), 21);
    number("count in one batch", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    ring_now("count two", ring, ring_timeout_of(&ring_hour, 2, 0), 22);
    ring_now("first", ring, REQUEST(0), 23);
    ring_now("second", ring, REQUEST(0), 24);
    ring_timed(ring, ring_timeout_of(&ring_hour, 2, 0), 25);
    ring_timed(ring, ring_timeout_of(&ring_hour, 1, 0), 26);
    ring_timed(ring, REQUEST(0), 27);
    number("two counts", ring_enter(ring->fd, 3, 0, 0));
    ring_drain(ring);
    ring_now("the rest", ring, REQUEST(0), 28);
    ring_timed(ring, ring_timeout_of(&ring_hour, 1, 0), 29);
    ring_timed(ring, REQUEST(0, .flags = ENTRY_SKIP), 30);
    number("skipped is not counted", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    ring_now("remove it", ring, ring_removal(29), 31);
    ring_after("count not reached", ring, ring_timeout_of(&ring_short, 5, 0), 32);
}

static void ring_removals(struct ring_view *ring) {
    ring_now("long", ring, ring_timeout_of(&ring_hour, 0, 0), 40);
    ring_now("remove", ring, ring_removal(40), 41);
    ring_now("remove none", ring, ring_removal(99), 42);
    struct ring_request asked = ring_removal(99);
    asked.length = 1;
    ring_now("remove length", ring, asked, 43);
    asked = ring_removal(99);
    asked.offset = 7;
    ring_now("remove offset", ring, asked, 44);
    asked = ring_removal(99);
    asked.operation_flags = 1;
    ring_now("remove flag", ring, asked, 45);
    asked = ring_removal(99);
    asked.flags = ENTRY_FIXED;
    ring_now("remove registered", ring, asked, 46);
    ring_timed(ring, ring_timeout_of(&ring_hour, 0, 0), 47);
    ring_timed(ring, ring_timeout_of(&ring_hour, 0, 0), 47);
    number("two alike", ring_enter(ring->fd, 2, 0, 0));
    ring_now("remove one", ring, ring_removal(47), 48);
    ring_now("remove other", ring, ring_removal(47), 49);
    ring_now("counted removal", ring, ring_timeout_of(&ring_hour, 1, 0), 50);
    ring_timed(ring, ring_timeout_of(&ring_hour, 0, 0), 51);
    ring_timed(ring, ring_removal(51), 52);
    number("removal counts", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    ring_now("long again", ring, ring_timeout_of(&ring_hour, 3, 0), 53);
    ring_now("update", ring, ring_update(53, &ring_short, 0), 54);
    number("updated", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("update none", ring, ring_update(98, &ring_short, 0), 55);
    ring_now("update nowhere", ring, ring_update(98, (void *)8, 0), 56);
    ring_now("update negative", ring, ring_update(98, &ring_negative, 0), 57);
    ring_now("update bad flag", ring, ring_update(98, &ring_short, TIME_SUCCEEDS), 58);
    ring_now("update linked", ring, ring_update(98, &ring_short, 1 << 4), 59);
    ring_timed(ring, ring_timeout_of(&ring_negative, 0, 0), 60);
    ring_timed(ring, REQUEST(0), 61);
    number("refusal stops", ring_enter(ring->fd, 2, 0, 0));
    ring_drain(ring);
    number("the left one", ring_enter(ring->fd, 1, 0, 0));
    ring_drain(ring);
}

static void ring_pause(word milliseconds) {
    sword pause[2] = {0, (sword)milliseconds * 1000000};
    call3(CALL_NANOSLEEP, (word)pause, 0, 0);
}

static void ring_waits(struct ring_view *ring) {
    ring_timed(ring, ring_timeout_of(&ring_long_wait, 0, 0), 70);
    ring_timed(ring, ring_timeout_of(&ring_short, 0, 0), 71);
    number("earlier ends the wait", ring_enter(ring->fd, 2, 2, RING_GETEVENTS));
    ring_drain(ring);
    number("then the later", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("posted without enter", ring, ring_timeout_of(&ring_short, 0, 0), 72);
    ring_pause(60);
    ring_drain(ring);
    struct ring_wait_argument argument = {0, 0, 0, (word)&ring_short};
    ring_timed(ring, REQUEST(0), 73);
    number("submitted then waited", ring_enter_with(ring->fd, 1, 2, RING_GETEVENTS | RING_EXTENDED, &argument));
    number("something is there", ring_enter_with(ring->fd, 0, 2, RING_GETEVENTS | RING_EXTENDED, &argument));
    ring_drain(ring);
    number("nothing came", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    number("nothing asked", ring_enter_with(ring->fd, 0, 0, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.time = (word)&ring_negative;
    number("negative wait", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.time = (word)&ring_before;
    number("negative nanoseconds", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.time = 8;
    number("wait time nowhere", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.time = (word)&ring_short;
    argument.mask = 8, argument.length = 4;
    number("short mask", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.length = 8;
    number("mask nowhere", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS | RING_EXTENDED, &argument));
    argument.mask = 0;
    ring_wait_size = 8;
    number("mask without extension", ring_enter_with(ring->fd, 0, 0, RING_GETEVENTS, (void *)8));
    number("mask read when waiting", ring_enter_with(ring->fd, 0, 1, RING_GETEVENTS, (void *)8));
    ring_wait_size = 24;
}

#ifndef __aarch64__
static void ring_interrupts(struct ring_view *ring) {
    word action[5] = {(word)queue_caught, 0x10000000 | 0x04000000, (word)queue_restore, 0, 0};
    call4(CALL_SIGACTION, 14, (word)action, 0, 8);
    sword once[4] = {0, 0, 0, 20000};
    call3(CALL_SETITIMER, 0, (word)once, 0);
    number("interrupted", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    call3(CALL_SETITIMER, 0, (word)once, 0);
    ring_timed(ring, REQUEST(0), 80);
    number("interrupted after submitting", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    call3(CALL_SETITIMER, 0, (word)once, 0);
    number("interrupted with an answer", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
}
#endif

// 出したプロセスが終わっても、時間切れは残る。
static void ring_leaves(struct ring_view *ring) {
    sword child = fork_process();
    if (child == 0) {
        ring_timed(ring, ring_timeout_of(&ring_long_wait, 0, 0), 90);
        ring_enter(ring->fd, 1, 0, 0);
        leave(0);
    }
    reap(child);
    number("left behind", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
}

static void ring_times(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_time_checks(&ring);
    ring_counts(&ring);
    ring_removals(&ring);
    ring_waits(&ring);
#ifndef __aarch64__
    ring_interrupts(&ring);
#endif
    ring_leaves(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
