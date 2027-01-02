// io_uring の名前を作り、消し、替える要求の場面。process.c が uring_open.h の後に取り込む。

enum { OP_RENAMEAT = 35, OP_UNLINKAT = 36, OP_MKDIRAT = 37, OP_SYMLINKAT = 38, OP_LINKAT = 39, REMOVE_DIRECTORY = 0x200, RENAME_NOREPLACE = 1, FOLLOW_LINKS = 0x400 };

static struct ring_request ring_rename_of(const char *from, const char *to, u32 flags) {
    return REQUEST(OP_RENAMEAT, .fd = HERE, .address = (word)from, .length = (u32)HERE, .offset = (int)(word)to, .operation_flags = flags);
}

static struct ring_request ring_unlink_of(sword at, const char *path, u32 flags) {
    return REQUEST(OP_UNLINKAT, .fd = at, .address = (word)path, .operation_flags = flags);
}

static struct ring_request ring_mkdir_of(sword at, const char *path, u32 mode) {
    return REQUEST(OP_MKDIRAT, .fd = at, .address = (word)path, .length = mode);
}

static struct ring_request ring_symlink_of(const char *target, const char *link) {
    return REQUEST(OP_SYMLINKAT, .fd = HERE, .address = (word)target, .offset = (int)(word)link);
}

static struct ring_request ring_link_of(const char *from, const char *to, u32 flags) {
    return REQUEST(OP_LINKAT, .fd = HERE, .address = (word)from, .length = (u32)HERE, .offset = (int)(word)to, .operation_flags = flags);
}

static const char *ring_names_home = "/dev/shm/ring_names", *ring_first = "/dev/shm/ring_names/first", *ring_second = "/dev/shm/ring_names/second", *ring_third = "/dev/shm/ring_names/third";

// 名前の指すものの種類と権限とリンクの数。無ければ errno。
static void ring_kind_of(const char *path) {
    for (int i = 0; i < 64; i++) ring_statx_answer[i] = 0;
    number(" status", six(CALL_STATX, (word)HERE, (word)path, 0x100, 0x7ff, (word)ring_statx_answer, 0));
    number(" mode", ring_statx_answer[7] & 0xffff);
    number(" links", ring_statx_answer[4]);
}

static void ring_make_names(struct ring_view *ring) {
    call3(CALL_UMASK, 027, 0, 0);
    ring_one("make directory", ring, ring_mkdir_of(HERE, ring_names_home, 0777));
    ring_kind_of(ring_names_home);
    ring_one("directory again", ring, ring_mkdir_of(HERE, ring_names_home, 0777));
    ring_one("parent missing", ring, ring_mkdir_of(HERE, "/dev/shm/ring_gone/under", 0777));
    sword home = opened_at(ring_names_home, 0);
    ring_one("relative directory", ring, ring_mkdir_of(home, "inner", 0700));
    ring_kind_of("/dev/shm/ring_names/inner");
    ring_one("bad directory", ring, ring_mkdir_of(999, "inner", 0700));
    sword file = call4(CALL_OPENAT, (word)HERE, (word)ring_first, OPEN_CREATE | 2, 0666);
    ring_one("symlink", ring, ring_symlink_of("first", ring_second));
    ring_kind_of(ring_second);
    ring_one("symlink again", ring, ring_symlink_of("first", ring_second));
    ring_one("empty target", ring, ring_symlink_of("", ring_third));
    ring_one("hard link", ring, ring_link_of(ring_first, ring_third, 0));
    ring_kind_of(ring_third);
    ring_one("link again", ring, ring_link_of(ring_first, ring_third, 0));
    ring_one("link missing", ring, ring_link_of("/dev/shm/ring_gone", "/dev/shm/ring_names/fourth", 0));
    ring_one("unknown link flag", ring, ring_link_of(ring_first, "/dev/shm/ring_names/fourth", 0x8000));
    ring_one("follow", ring, ring_link_of(ring_second, "/dev/shm/ring_names/fourth", FOLLOW_LINKS));
    ring_kind_of("/dev/shm/ring_names/fourth");
    call3(CALL_CLOSE, (word)file, 0, 0);
    call3(CALL_CLOSE, (word)home, 0, 0);
}

static void ring_move_names(struct ring_view *ring) {
    ring_one("no replace", ring, ring_rename_of(ring_third, ring_first, RENAME_NOREPLACE));
    ring_one("unknown rename flag", ring, ring_rename_of(ring_third, ring_first, 0x80));
    ring_one("rename", ring, ring_rename_of("/dev/shm/ring_names/fourth", "/dev/shm/ring_names/moved", 0));
    ring_kind_of("/dev/shm/ring_names/moved");
    ring_kind_of("/dev/shm/ring_names/fourth");
    ring_one("rename missing", ring, ring_rename_of("/dev/shm/ring_gone", ring_first, 0));
    ring_one("rename onto a directory", ring, ring_rename_of(ring_first, ring_names_home, 0));
    ring_one("rename empty", ring, ring_rename_of(ring_first, "", 0));
    ring_one("rename nowhere", ring, ring_rename_of(ring_first, (const char *)8, 0));
}

static void ring_remove_names(struct ring_view *ring) {
    ring_one("not empty", ring, ring_unlink_of(HERE, ring_names_home, REMOVE_DIRECTORY));
    ring_one("unlink a directory", ring, ring_unlink_of(HERE, "/dev/shm/ring_names/inner", 0));
    ring_one("remove a file as a directory", ring, ring_unlink_of(HERE, ring_first, REMOVE_DIRECTORY));
    ring_one("unknown unlink flag", ring, ring_unlink_of(HERE, ring_first, 0x400));
    ring_one("unlink symlink", ring, ring_unlink_of(HERE, ring_second, 0));
    ring_kind_of(ring_second);
    ring_one("unlink first", ring, ring_unlink_of(HERE, ring_first, 0));
    ring_kind_of(ring_third);
    ring_one("unlink again", ring, ring_unlink_of(HERE, ring_first, 0));
    ring_one("unlink third", ring, ring_unlink_of(HERE, ring_third, 0));
    ring_one("unlink moved", ring, ring_unlink_of(HERE, "/dev/shm/ring_names/moved", 0));
    ring_one("remove inner", ring, ring_unlink_of(HERE, "/dev/shm/ring_names/inner", REMOVE_DIRECTORY));
}

// 使わない欄と登録した記述子。
static void ring_name_fields(struct ring_view *ring) {
    const struct ring_request plain[5] = {ring_rename_of(ring_first, ring_second, 0), ring_unlink_of(HERE, ring_first, 0), ring_mkdir_of(HERE, ring_first, 0), ring_symlink_of("x", ring_first), ring_link_of(ring_first, ring_second, 0)};
    for (int at = 0; at < 5; at++) {
        struct ring_request asked = plain[at];
        asked.buffer_index = 1;
        ring_one("buffer index", ring, asked);
        asked = plain[at];
        asked.file_index = 1;
        ring_one("splice", ring, asked);
        asked = plain[at];
        asked.flags = ENTRY_FIXED;
        ring_one("fixed", ring, asked);
    }
    struct ring_request asked = ring_unlink_of(HERE, ring_first, 0);
    asked.offset = 1;
    ring_one("unlink offset", ring, asked);
    asked = ring_unlink_of(HERE, ring_first, 0);
    asked.length = 1;
    ring_one("unlink length", ring, asked);
    asked = ring_mkdir_of(HERE, ring_first, 0);
    asked.offset = 1;
    ring_one("mkdir offset", ring, asked);
    asked = ring_mkdir_of(HERE, ring_first, 0);
    asked.operation_flags = 1;
    ring_one("mkdir flags", ring, asked);
    asked = ring_symlink_of("x", ring_first);
    asked.length = 1;
    ring_one("symlink length", ring, asked);
}

// 失敗しても鎖は続き、受け付けで断る要求は鎖の全てを取り消す。名前は受け付けで読む。
static void ring_name_chains(struct ring_view *ring) {
    struct ring_request chained[2] = {ring_flagged(ring_unlink_of(HERE, "/dev/shm/ring_gone", 0), LINKED), ring_nothing_to_do()};
    ring_chain("after a failed unlink", ring, chained, 2, 2, 61);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_unlink_of(HERE, "", 0);
    ring_chain("before an empty name", ring, chained, 2, 2, 71);
    chained[1] = ring_open_of(HERE, "", 0, 0);
    ring_chain("before an empty open", ring, chained, 2, 2, 81);
    chained[1] = ring_statx_of(HERE, "", 0, 0x7ff);
    ring_chain("before an empty statx", ring, chained, 2, 2, 91);
    int ends[2];
    ring_pipe(ends);
    ring_name_of(ring_first);
    chained[0] = ring_flagged(ring_read_from(ends[0], 1), LINKED);
    chained[1] = ring_mkdir_of(HERE, ring_name_buffer, 0700);
    ring_chain("make after a read", ring, chained, 2, 0, 101);
    ring_name_of(ring_second);
    ring_send(ends[1]);
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_kind_of(ring_first);
    ring_kind_of(ring_second);
    ring_shut(ends);
    ring_one("remove made", ring, ring_unlink_of(HERE, ring_first, REMOVE_DIRECTORY));
    ring_one("remove home", ring, ring_unlink_of(HERE, ring_names_home, REMOVE_DIRECTORY));
}

static void ring_name_changes(void) {
    struct ring_view ring;
    ring_open_view(&ring, 16, 0);
    ring_make_names(&ring);
    ring_move_names(&ring);
    ring_remove_names(&ring);
    ring_name_fields(&ring);
    ring_name_chains(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
