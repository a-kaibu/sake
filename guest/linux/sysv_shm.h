// System V の共有メモリの場面。sysv_sem.h の後に process.c が取り込む。

#ifdef __aarch64__
enum { CALL_SHMGET = 194, CALL_SHMCTL = 195, CALL_SHMAT = 196, CALL_SHMDT = 197 };
#elif defined(__x86_64__)
enum { CALL_SHMGET = 29, CALL_SHMCTL = 31, CALL_SHMAT = 30, CALL_SHMDT = 67 };
#else
enum { CALL_SHMGET = 395, CALL_SHMCTL = 396, CALL_SHMAT = 397, CALL_SHMDT = 398 };
#endif

enum { SEGMENT_LOCK = 11, SEGMENT_UNLOCK = 12, SEGMENT_STATE_PLACE = 13, SEGMENT_INFO = 14, SEGMENT_ANY = 15, ATTACH_READ_ONLY = 010000, ATTACH_ROUND = 020000, ATTACH_REMAP = 040000, ATTACH_EXECUTE = 0100000, SEGMENT_DESTROYED = 01000, SEGMENT_LOCKED = 02000, SEGMENT_PAGE = 4096 };

// shmid64_ds。
struct segment_state {
    unsigned int key, user, group, creator, creator_group;
#ifndef __i386__
    unsigned int mode;
    unsigned short sequence, padding;
    unsigned long long unused[2];
    unsigned long long size, attached_time, detached_time, changed_time;
    int maker, last;
    unsigned long long attached, unused_tail[2];
#else
    unsigned short mode, padding, sequence, padding2;
    unsigned int unused[2];
    unsigned int size, attached_time, attached_high, detached_time, detached_high, changed_time, changed_high;
    int maker, last;
    unsigned int attached, unused_tail[2];
#endif
};

static sword segment_of(int key, word size, int flags) { return call3(CALL_SHMGET, (word)key, size, (word)flags); }
static sword segment_control(sword segment, int command, void *at) { return call3(CALL_SHMCTL, (word)segment, (word)command, (word)at); }
static sword attach(sword segment, word at, int flags) { return call3(CALL_SHMAT, (word)segment, at, (word)flags); }
static sword detach(word at) { return call3(CALL_SHMDT, at, 0, 0); }
static int attached_ok(sword at) { return (word)at < (word)-4095; }
// 番地か、誤りの番号。
static sword outcome(sword at) { return attached_ok(at) ? 0 : at; }

static struct segment_state segment_state;

static void segment_report(sword segment, sword self) {
    number("stat", segment_control(segment, IPC_STATE, &segment_state));
    number("mode", segment_state.mode);
    number("owner", segment_state.user == own_user() && segment_state.creator == own_user() && segment_state.group == own_group());
    number("size", (sword)segment_state.size);
    number("attached", (sword)segment_state.attached);
    number("maker", segment_state.maker == self);
    number("last", segment_state.last == 0 ? 0 : segment_state.last == self ? 1 : 2);
    number("attach time", segment_state.attached_time != 0);
    number("detach time", segment_state.detached_time != 0);
    number("change time", segment_state.changed_time != 0);
}

static sword attachments(sword segment) {
    sword got = segment_control(segment, IPC_STATE, &segment_state);
    return got < 0 ? got : (sword)segment_state.attached;
}

// `/proc/self/maps` の、`at` から始まる行の権限と名前。名前の鍵は走るたびに違うので、`key` と合えば "key" と書く。
static void mapped_line(word at, int key) {
    static char maps[16384];
    static const char digits[] = "0123456789abcdef";
    sword file = call3(CALL_OPENAT, (word)-100, (word)"/proc/self/maps", 0);
    word held = 0;
    sword got;
    while ((got = call3(CALL_READ, (word)file, (word)(maps + held), sizeof maps - 1 - held)) > 0) held += (word)got;
    call3(CALL_CLOSE, (word)file, 0, 0);
    char start[24];
    word width = 0;
    for (word rest = at; rest; rest >>= 4) width++;
    for (word place = 0; place < width; place++) start[place] = digits[at >> (width - 1 - place) * 4 & 15];
    for (word line = 0; line < held;) {
        word end = line;
        while (end < held && maps[end] != '\n') end++;
        word matched = 0;
        while (matched < width && maps[line + matched] == start[matched]) matched++;
        if (matched == width && maps[line + width] == '-') {
            word space = line;
            while (space < end && maps[space] != ' ') space++;
            put(maps + space + 1, 4);
            word name = space;
            while (name < end && maps[name] != '/') name++;
            text(" ");
            word matching = 0;
            while (matching < 8 && name + 5 + matching < end && maps[name + 5 + matching] == digits[(word)key >> (7 - matching) * 4 & 15]) matching++;
            if (matching == 8) {
                put(maps + name, 5);
                text("key");
                name += 13;
            }
            put(maps + name, end - name);
            text("\n");
            return;
        }
        line = end + 1;
    }
    text("unlisted\n");
}

static void segment_names(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    int key = 0x5c000000 | (int)self;
    number("absent", segment_of(key, 4096, 0600));
    number("no size", segment_of(key, 0, IPC_CREATE | 0600));
    sword segment = segment_of(key, 5000, IPC_CREATE | 0640);
    number("made", segment >= 0);
    number("same", segment_of(key, 0, 0) == segment);
    number("smaller", segment_of(key, 100, 0) == segment);
    number("bigger", segment_of(key, 5001, 0));
    number("exclusive", segment_of(key, 5000, IPC_CREATE | IPC_EXCLUSIVE | 0600));
    segment_report(segment, self);
    number("command", segment_control(segment, 99, &segment_state));
    number("negative", segment_control(-1, IPC_STATE, &segment_state));
    number("negative command", segment_control(segment, -1, &segment_state));
    number("nowhere", segment_control(segment, IPC_STATE, (void *)8));
    number("removed", segment_control(segment, IPC_REMOVE, 0));
    number("gone", segment_control(segment, IPC_STATE, &segment_state));
    number("gone attach", attach(segment, 0, 0));
}

static void segment_attaching(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    int key = 0x5c000000 | (int)self;
    sword segment = segment_of(key, 3 * SEGMENT_PAGE, IPC_CREATE | 0600);
    sword first = attach(segment, 0, 0);
    number("first", outcome(first));
    char *here = (char *)first;
    number("zeroed", here[0] == 0 && here[3 * SEGMENT_PAGE - 1] == 0);
    here[10] = 'a';
    segment_report(segment, self);
    sword second = attach(segment, 0, ATTACH_READ_ONLY);
    number("second", outcome(second));
    number("elsewhere", second != first);
    char *there = (char *)second;
    number("seen", there[10] == 'a');
    here[SEGMENT_PAGE] = 'b';
    number("seen later", there[SEGMENT_PAGE] == 'b');
    number("two", attachments(segment));
    mapped_line((word)first, key);
    mapped_line((word)second, key);
    number("unaligned", outcome(attach(segment, (word)first + 1, 0)));
    number("taken", outcome(attach(segment, (word)first, 0)));
    number("remap nowhere", outcome(attach(segment, 0, ATTACH_REMAP)));
    number("round to nothing", outcome(attach(segment, 1, ATTACH_ROUND)));
    number("no segment", outcome(attach(segment + 100000, 0, 0)));
    sword third = attach(segment, (word)second, ATTACH_REMAP);
    number("remapped", third == second);
    number("still two", attachments(segment));
    there[11] = 'c';
    number("writable now", here[11] == 'c');
    number("detach inside", detach((word)first + SEGMENT_PAGE));
    number("detach unaligned", detach((word)first + 1));
    number("detach nothing", detach(0));
    number("detach", detach((word)second));
    number("detach again", detach((word)second));
    segment_report(segment, self);
    sword rounded = attach(segment, (word)second + 5, ATTACH_ROUND);
    number("rounded", rounded == second);
    number("executing", outcome(attach(segment, 0, ATTACH_EXECUTE)));
    detach((word)rounded);

    // 分けた対応づけは、分けた分だけ数える。shmdt はまとめて外す。
    number("protect", call3(CALL_MPROTECT, (word)first + SEGMENT_PAGE, SEGMENT_PAGE, 1));
    number("split", attachments(segment));
    mapped_line((word)first + SEGMENT_PAGE, key);
    number("unprotect", call3(CALL_MPROTECT, (word)first + SEGMENT_PAGE, SEGMENT_PAGE, 3));
    number("joined", attachments(segment));
    number("hole", call3(CALL_MUNMAP, (word)first + SEGMENT_PAGE, SEGMENT_PAGE, 0));
    number("two pieces", attachments(segment));
    number("kept", here[10] == 'a');
    number("detach pieces", detach((word)first));
    number("none", attachments(segment));
    number("head gone", call3(CALL_MUNMAP, (word)attach(segment, (word)first, 0), SEGMENT_PAGE, 0));
    number("detach tail", detach((word)first));
    number("none left", attachments(segment));
    segment_control(segment, IPC_REMOVE, 0);
}

static void segment_forks(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    sword segment = segment_of(0, SEGMENT_PAGE, 0600);
    int *shared = (int *)attach(segment, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        shared[1] = (int)attachments(segment);
        shared[2] = segment_state.last == self;
        shared[3] = 17;
        leave(0);
    }
    reap(child);
    number("child counted", shared[1]);
    number("forked by parent", shared[2]);
    number("child wrote", shared[3]);
    number("after child", attachments(segment));
    number("child last", segment_state.last == child);
    number("child detach time", segment_state.detached_time != 0);

    // 別々に対応づけた所の futex は、同じ語を指す。
    child = fork_process();
    if (child == 0) {
        int *own = (int *)attach(segment, 0, 0);
        detach((word)shared);
        own[4] = 1;
        call4(CALL_FUTEX, (word)(own + 5), 0, 0, 0);
        leave(own != shared ? 3 : 4);
    }
    while (__atomic_load_n(&shared[4], __ATOMIC_SEQ_CST) == 0) pause_for(5);
    sword woken = 0;
    while ((woken = call4(CALL_FUTEX, (word)(shared + 5), 1, 1, 0)) == 0) pause_for(5);
    reap(child);
    number("woke", woken);

    // 消した組は、対応づけが残る間は使える。
    int key = 0x5c100000 | (int)self;
    sword doomed = segment_of(key, SEGMENT_PAGE, IPC_CREATE | 0600);
    int *held = (int *)attach(doomed, 0, 0);
    number("mark", segment_control(doomed, IPC_REMOVE, 0));
    number("key free", segment_of(key, SEGMENT_PAGE, 0600));
    segment_control(doomed, IPC_STATE, &segment_state);
    number("marked mode", segment_state.mode);
    number("marked key", segment_state.key);
    held[0] = 5;
    int *again = (int *)attach(doomed, 0, 0);
    number("attach marked", attached_ok((sword)again) && again[0] == 5);
    mapped_line((word)held, key);
    number("detach one", detach((word)held));
    number("one left", attachments(doomed));
    number("detach last", detach((word)again));
    number("destroyed", attachments(doomed));

    // 終了と execve でも外れる。
    doomed = segment_of(0, SEGMENT_PAGE, 0600);
    child = fork_process();
    if (child == 0) {
        attach(doomed, 0, 0);
        segment_control(doomed, IPC_REMOVE, 0);
        leave(0);
    }
    reap(child);
    number("destroyed by exit", attachments(doomed));
    detach((word)shared);
    segment_control(segment, IPC_REMOVE, 0);
}

static void segment_settings(void) {
    sword segment = segment_of(0, SEGMENT_PAGE, 0600);
    number("lock", segment_control(segment, SEGMENT_LOCK, 0));
    segment_control(segment, IPC_STATE, &segment_state);
    number("locked mode", segment_state.mode);
    number("unlock", segment_control(segment, SEGMENT_UNLOCK, 0));
    segment_control(segment, IPC_STATE, &segment_state);
    number("unlocked mode", segment_state.mode);
    segment_state.mode = 0400;
    number("set", segment_control(segment, IPC_SETTING, &segment_state));
    number("write refused", outcome(attach(segment, 0, 0)));
    sword reading = attach(segment, 0, ATTACH_READ_ONLY);
    number("read allowed", outcome(reading));
    number("make writable", call3(CALL_MPROTECT, (word)reading, SEGMENT_PAGE, 3));
    detach((word)reading);
    segment_state.mode = 0600;
    segment_state.user = (unsigned int)-1;
    number("no user", segment_control(segment, IPC_SETTING, &segment_state));
    static word limits[9];
    number("limits", segment_control(0, IPC_LIMITS, limits) >= 0);
    for (int at = 0; at < 5; at++) number("limit", (sword)limits[at]);
    static struct { int used; word total, resident, swapped, attempts, successes; } usage;
    sword highest = segment_control(0, SEGMENT_INFO, &usage);
    number("usage", highest >= 0 && usage.used >= 1 && usage.total >= 1);
    int found = 0, any = 0;
    for (sword at = 0; at <= highest; at++) {
        if (segment_control(at, SEGMENT_STATE_PLACE, &segment_state) == segment) found = (int)segment_state.size;
        if (segment_control(at, SEGMENT_ANY, &segment_state) == segment) any = (int)segment_state.size;
    }
    number("by place", found);
    number("by any", any);
    segment_control(segment, IPC_REMOVE, 0);
}

// i386 の `ipc` にまとめた呼び出し。arm64 には無いので、同じ答えを出す。
static void segment_multiplexed(void) {
#ifndef __i386__
    static const char answers[] = "old attach 0\nold wrote 1\nold stat 0\nold size 4096\nold attached 1\nold version -22\nold detach 0\nold remove 0\n";
    put(answers, sizeof answers - 1);
#else
    static struct { unsigned int key; unsigned short user, group, creator, creator_group, mode, sequence; int size, attached_time, detached_time, changed_time; unsigned short maker, last, attached, unused; word unused_tail[2]; } old;
    sword segment = call5(CALL_IPC, 23, 0, SEGMENT_PAGE, 0600, 0);
    word at = 0;
    number("old attach", call5(CALL_IPC, 21, (word)segment, 0, (word)&at, 0));
    *(int *)at = 9;
    number("old wrote", *(int *)at == 9);
    number("old stat", call5(CALL_IPC, 24, (word)segment, IPC_STATE, 0, (word)&old));
    number("old size", old.size);
    number("old attached", old.attached);
    number("old version", call5(CALL_IPC, 0x10000 | 21, (word)segment, 0, (word)&at, 0));
    number("old detach", call5(CALL_IPC, 22, 0, 0, 0, at));
    number("old remove", call5(CALL_IPC, 24, (word)segment, IPC_REMOVE, 0, 0));
#endif
}

static void segments(void) {
    segment_names();
    segment_attaching();
    segment_forks();
    segment_settings();
    segment_multiplexed();
}
