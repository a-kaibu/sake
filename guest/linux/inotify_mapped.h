// inotify の、対応づけ中と実行中のファイルの場面。inotify.h の後に process.c が取り込む。


static word mapping_of(sword fd, word length, word protection, word flags) { return (word)map(0, length, protection, flags, (word)fd); }
static void unmap_at(word at, word length) { call3(CALL_MUNMAP, at, length, 0); }

static void mapped_watch(int queue, const char *path) { number("mapped watch", watch_of(queue, path, NOTIFY_ALL) > 0); }

static void filled(const char *path) {
    static char page[3 * PAGE];
    sword fd = opened(path, 01101);
    call3(CALL_WRITE, (word)fd, (word)page, sizeof page);
    closed(fd);
}

static void notify_mappings(int queue) {
    filled("mapped");
    mapped_watch(queue, "mapped");
    sword fd = opened("mapped", 0);
    word at = mapping_of(fd, 3 * PAGE, 1, 2);
    notified("mapped", queue);
    closed(fd);
    notified("descriptor closed", queue);
    unmap_at(at + PAGE, PAGE);
    notified("hole", queue);
    unmap_at(at, PAGE);
    notified("first", queue);
    unmap_at(at + 2 * PAGE, PAGE);
    notified("last", queue);
    fd = opened("mapped", 2);
    word shared = mapping_of(fd, PAGE, 1, 1), own = mapping_of(fd, PAGE, 3, 2);
    closed(fd);
    unmap_at(shared, PAGE);
    notified("one of two", queue);
    unmap_at(own, PAGE);
    notified("both", queue);
    fd = opened("mapped", 0);
    at = mapping_of(fd, PAGE, 1, 2);
    closed(fd);
    call3(CALL_MPROTECT, at, PAGE, 0);
    notified("protected", queue);
    map(at, PAGE, 3, 0x32, (word)-1);
    notified("covered", queue);
    unmap_at(at, PAGE);
    fd = opened("mapped", 0);
    at = mapping_of(fd, PAGE, 1, 2);
    closed(fd);
    int ready[2], go[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        closed(go[1]);
        call3(CALL_READ, (word)go[0], (word)&byte, 1);
        leave(0);
    }
    unmap_at(at, PAGE);
    notified("parent unmapped", queue);
    closed(go[1]);
    reap(child);
    notified("child gone", queue);
    closed(go[0]), closed(ready[0]), closed(ready[1]);
    fd = opened("mapped", 0);
    at = mapping_of(fd, PAGE, 1, 2);
    closed(fd);
    removed("mapped", 0);
    notified("unlinked mapped", queue);
    unmap_at(at, PAGE);
    notified("unlinked unmapped", queue);
}

static void copied_program(const char *to) {
    static char block[4096];
    sword from = opened("/proc/self/exe", 0), into = call4(CALL_OPENAT, (word)-100, (word)to, 01101, 0700);
    for (sword got; (got = call3(CALL_READ, (word)from, (word)block, sizeof block)) > 0;) call3(CALL_WRITE, (word)into, (word)block, (word)got);
    closed(from);
    closed(into);
}

// 子で `path` を実行し、始まるまで待つ。子は標準入力が閉じるまで居る。答えは子と、閉じる端。
static sword started(const char *path, int *release) {
    int ready[2], go[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_DUP3, (word)go[0], 0, 0);
        call3(CALL_DUP3, (word)ready[1], 9, 0);
        closed(go[1]), closed(ready[0]);
        const char *arguments[] = {path, "inotify_child", 0};
        const char *environment[] = {0};
        number("refused", call3(CALL_EXECVE, (word)path, (word)arguments, (word)environment));
        leave(1);
    }
    closed(go[0]), closed(ready[1]);
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    closed(ready[0]);
    *release = go[1];
    return child;
}

static void finished(sword child, int release) {
    closed(release);
    reap(child);
}

static void inotify_child(void) {
    char byte;
    call3(CALL_WRITE, 9, (word) "x", 1);
    closed(9);
    call3(CALL_READ, 0, (word)&byte, 1);
}

static void notify_programs(int queue) {
    copied_program("program");
    mapped_watch(queue, "program");
    int release;
    sword child = started("./program", &release);
    notified("running", queue);
    finished(child, release);
    notified("ended", queue);
    child = started("./program", &release);
    notified("running again", queue);
    removed("program", 0);
    notified("unlinked running", queue);
    finished(child, release);
    notified("unlinked ended", queue);
    copied_program("program");
    sword script = call4(CALL_OPENAT, (word)-100, (word) "script", 01101, 0700);
    call3(CALL_WRITE, (word)script, (word) "#!./program inotify_child\n", 26);
    closed(script);
    mapped_watch(queue, "script");
    child = started("./script", &release);
    notified("script running", queue);
    finished(child, release);
    notified("script ended", queue);
    sword junk = call4(CALL_OPENAT, (word)-100, (word) "junk", 01101, 0700);
    call3(CALL_WRITE, (word)junk, (word) "junk", 4);
    closed(junk);
    mapped_watch(queue, "junk");
    child = started("./junk", &release);
    finished(child, release);
    notified("junk", queue);
    removed("program", 0);
    removed("script", 0);
    removed("junk", 0);
}
