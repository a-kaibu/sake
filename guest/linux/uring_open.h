// io_uring のファイルを開く要求と状態を読む要求の場面。process.c が uring_linktimeout.h の後に取り込む。

// `O_DIRECTORY` は CPU で値が違う。
#ifdef __aarch64__
#define RING_DIRECTORY 040000
#elif defined(__x86_64__)
#define RING_DIRECTORY 0200000
#else
#define RING_DIRECTORY 0200000
#endif

enum { OP_OPENAT = 18, OP_STATX = 21, OPEN_CREATE = 0100, OPEN_EXCLUSIVE = 0200, OPEN_TRUNCATE = 01000, OPEN_NONBLOCK = 04000, OPEN_CLOEXEC = 02000000, OPEN_DIRECTORY = RING_DIRECTORY, HERE = -100 };

static struct ring_request ring_open_of(sword at, const char *path, u32 flags, u32 mode) {
    return REQUEST(OP_OPENAT, .fd = at, .address = (word)path, .length = mode, .operation_flags = flags);
}

static u32 ring_statx_answer[64];

static struct ring_request ring_statx_of(sword at, const char *path, u32 flags, u32 mask) {
    return REQUEST(OP_STATX, .fd = at, .offset = (int)(word)ring_statx_answer, .address = (word)path, .length = mask, .operation_flags = flags);
}

// 答えと、読めた状態のうち環境に左右されない欄。
static void ring_stated(const char *name, struct ring_view *ring, struct ring_request asked) {
    for (int i = 0; i < 64; i++) ring_statx_answer[i] = 0;
    ring_one(name, ring, asked);
    number("mode", ring_statx_answer[7] & 0xffff);
    number("links", ring_statx_answer[4]);
    number("size", ring_statx_answer[10]);
}

static char ring_name_buffer[64];

static void ring_name_of(const char *path) {
    word i = 0;
    for (; path[i]; i++) ring_name_buffer[i] = path[i];
    ring_name_buffer[i] = 0;
}

static const char *ring_open_path = "/dev/shm/ring_open", *ring_other_path = "/dev/shm/ring_open_other";

static void ring_open_plain(struct ring_view *ring) {
    static char long_name[5000];
    for (int i = 0; i < 4999; i++) long_name[i] = 'a';
    call3(CALL_UNLINKAT, (word)HERE, (word)ring_open_path, 0);
    call3(CALL_UNLINKAT, (word)HERE, (word)ring_other_path, 0);
    call3(CALL_UMASK, 027, 0, 0);
    ring_one("missing", ring, ring_open_of(HERE, ring_open_path, 0, 0));
    ring_one("create", ring, ring_open_of(HERE, ring_open_path, OPEN_CREATE | OPEN_TRUNCATE | 2, 0666));
    ring_one("exists", ring, ring_open_of(HERE, ring_open_path, OPEN_CREATE | OPEN_EXCLUSIVE, 0666));
    ring_one("again", ring, ring_open_of(HERE, ring_open_path, OPEN_CLOEXEC, 0));
    number("descriptor flags", call3(CALL_FCNTL, 4, 1, 0));
    number("status flags", call3(CALL_FCNTL, 4, 3, 0) & 07003);
    ring_one("not waiting", ring, ring_open_of(HERE, ring_open_path, OPEN_NONBLOCK, 0));
    number("status flags", call3(CALL_FCNTL, 5, 3, 0) & 07003);
    sword directory = opened_at("/dev/shm", 0);
    ring_one("relative", ring, ring_open_of(directory, "ring_open", 0, 0));
    ring_one("under a file", ring, ring_open_of(3, "ring_open", 0, 0));
    ring_one("bad directory", ring, ring_open_of(999, "ring_open", 0, 0));
    ring_one("absolute ignores it", ring, ring_open_of(999, ring_open_path, 0, 0));
    ring_one("directory", ring, ring_open_of(HERE, "/dev/shm", OPEN_DIRECTORY, 0));
    ring_one("not a directory", ring, ring_open_of(HERE, ring_open_path, OPEN_DIRECTORY, 0));
    ring_one("path only", ring, ring_open_of(HERE, ring_open_path, PATH_ONLY, 0));
    ring_one("empty name", ring, ring_open_of(HERE, "", 0, 0));
    ring_one("long name", ring, ring_open_of(HERE, long_name, 0, 0));
    ring_one("name nowhere", ring, ring_open_of(HERE, (const char *)8, 0, 0));
    struct ring_request asked = ring_open_of(HERE, ring_open_path, 0, 0);
    asked.buffer_index = 1;
    ring_one("buffer index", ring, asked);
    asked = ring_open_of(HERE, ring_open_path, 0, 0);
    asked.flags = ENTRY_FIXED;
    ring_one("fixed directory", ring, asked);
    ring_one("priority", ring, REQUEST(OP_OPENAT, .priority = 1, .fd = HERE, .address = (word)ring_open_path));
    number("next descriptor", opened_at(ring_open_path, 0));
    for (sword fd = 3; fd < 24; fd++)
        if (fd != ring->fd) call3(CALL_CLOSE, (word)fd, 0, 0);
}

// 名前は受け付けで読む。
static void ring_open_names(struct ring_view *ring) {
    ring_name_of(ring_open_path);
    struct ring_request chained[2] = {ring_flagged(ring_read_from(0, 0), LINKED), ring_open_of(HERE, ring_name_buffer, 0, 0)};
    int ends[2];
    ring_pipe(ends);
    chained[0] = ring_flagged(ring_read_from(ends[0], 1), LINKED);
    ring_chain("open after a read", ring, chained, 2, 0, 11);
    ring_name_of("/dev/shm/ring_gone");
    ring_send(ends[1]);
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
    for (sword fd = 3; fd < 24; fd++)
        if (fd != ring->fd) call3(CALL_CLOSE, (word)fd, 0, 0);
}

// 失敗が鎖の後ろを取り消すか。
static void ring_open_links(struct ring_view *ring) {
    struct ring_request chained[2] = {ring_flagged(ring_open_of(HERE, "/dev/shm/ring_gone", 0, 0), LINKED), ring_nothing_to_do()};
    ring_chain("failed open", ring, chained, 2, 2, 21);
    chained[0] = ring_flagged(ring_statx_of(HERE, "/dev/shm/ring_gone", 0, 0x7ff), LINKED);
    ring_chain("failed statx", ring, chained, 2, 2, 31);
    chained[0] = ring_flagged(ring_statx_of(HERE, ring_open_path, 0x8000000, 0x7ff), LINKED);
    ring_chain("refused statx", ring, chained, 2, 2, 41);
    chained[0] = ring_flagged(ring_open_of(HERE, ring_open_path, 0, 0), LINKED);
    ring_chain("opened", ring, chained, 2, 2, 51);
    call3(CALL_CLOSE, 3 == ring->fd ? 4 : 3, 0, 0);
}

static void ring_status_checks(struct ring_view *ring) {
    sword file = opened_at(ring_open_path, 2);
    ring_stated("by name", ring, ring_statx_of(HERE, ring_open_path, 0, 0x7ff));
    ring_stated("by descriptor", ring, ring_statx_of(file, "", 0x1000, 0x7ff));
    ring_stated("empty without flag", ring, ring_statx_of(file, "", 0, 0x7ff));
    ring_one("directory", ring, ring_statx_of(HERE, "/dev/shm", 0, 1));
    number("mode", ring_statx_answer[7] & 0xffff);
    ring_stated("missing", ring, ring_statx_of(HERE, "/dev/shm/ring_gone", 0, 0x7ff));
    ring_stated("reserved mask", ring, ring_statx_of(HERE, ring_open_path, 0, 0x80000000u));
    ring_stated("unknown flag", ring, ring_statx_of(HERE, ring_open_path, 0x8000000, 0x7ff));
    ring_stated("two syncs", ring, ring_statx_of(HERE, ring_open_path, 0x6000, 0x7ff));
    ring_stated("bad directory", ring, ring_statx_of(999, "x", 0, 0x7ff));
    ring_stated("name nowhere", ring, ring_statx_of(HERE, (const char *)8, 0, 0x7ff));
    struct ring_request asked = ring_statx_of(HERE, ring_open_path, 0, 0x7ff);
    asked.offset = 8;
    ring_one("answer nowhere", ring, asked);
    asked = ring_statx_of(HERE, ring_open_path, 0, 0x7ff);
    asked.buffer_index = 1;
    ring_one("buffer index", ring, asked);
    asked = ring_statx_of(HERE, ring_open_path, 0, 0x7ff);
    asked.file_index = 1;
    ring_one("splice", ring, asked);
    asked = ring_statx_of(HERE, ring_open_path, 0, 0x7ff);
    asked.flags = ENTRY_FIXED;
    ring_one("fixed directory", ring, asked);
    ring_one("priority", ring, REQUEST(OP_STATX, .priority = 1, .fd = HERE, .address = (word)ring_open_path));
    call3(CALL_CLOSE, (word)file, 0, 0);
}

static void ring_openings(void) {
    struct ring_view ring;
    ring_open_view(&ring, 16, 0);
    ring_open_plain(&ring);
    ring_open_names(&ring);
    ring_open_links(&ring);
    ring_status_checks(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
