// System V の伝文の列の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_MSGGET = 186, CALL_MSGCTL = 187, CALL_MSGRCV = 188, CALL_MSGSND = 189, CALL_GETGID = 176 };
#elif defined(__x86_64__)
enum { CALL_MSGGET = 68, CALL_MSGCTL = 71, CALL_MSGRCV = 70, CALL_MSGSND = 69, CALL_GETGID = 104 };
#else
enum { CALL_MSGGET = 399, CALL_MSGSND = 400, CALL_MSGRCV = 401, CALL_MSGCTL = 402, CALL_IPC = 117, CALL_GETGID = 200, IPC_STRUCTURE_64 = 0x100 };
#endif

enum { IPC_CREATE = 01000, IPC_EXCLUSIVE = 02000, IPC_DONT_WAIT = 04000, IPC_REMOVE = 0, IPC_SETTING = 1, IPC_STATE = 2, IPC_LIMITS = 3, MESSAGE_STATE = 11, MESSAGE_LIMITS = 12, MESSAGE_ANY = 13, MESSAGE_TRUNCATE = 010000, MESSAGE_EXCEPT = 020000, MESSAGE_COPY = 040000 };

// msqid64_ds。
struct queue_state {
    unsigned int key, user, group, creator, creator_group;
#ifndef __i386__
    unsigned int mode;
    unsigned short sequence, padding;
    unsigned long long unused[2];
    unsigned long long sent, received, changed;
    unsigned long long bytes, count, capacity;
#else
    unsigned short mode, padding, sequence, padding2;
    unsigned int unused[2];
    unsigned int sent, sent_high, received, received_high, changed, changed_high;
    unsigned int bytes, count, capacity;
#endif
    int sender, receiver;
    word unused_tail[2];
};

struct message {
    sword type;
    char text[8200];
};

static struct message outgoing, incoming;

static unsigned int own_user(void) { return (unsigned int)call3(CALL_GETUID, 0, 0, 0); }
static unsigned int own_group(void) { return (unsigned int)call3(CALL_GETGID, 0, 0, 0); }

static sword queue_of(int key, int flags) { return call3(CALL_MSGGET, (word)key, (word)flags, 0); }

static sword queue_control(sword queue, int command, void *at) {
    return call3(CALL_MSGCTL, (word)queue, (word)command, (word)at);
}

static sword post(sword queue, sword type, const char *text, word size, int flags) {
    outgoing.type = type;
    for (word at = 0; at < size && text[at]; at++) outgoing.text[at] = text[at];
    return call4(CALL_MSGSND, (word)queue, (word)&outgoing, size, (word)flags);
}

static sword take(sword queue, word room, sword type, int flags) {
    for (int at = 0; at < 16; at++) incoming.text[at] = 0;
    incoming.type = 0;
    return call5(CALL_MSGRCV, (word)queue, (word)&incoming, room, (word)type, (word)flags);
}

static void taken(const char *name, sword queue, word room, sword type, int flags) {
    sword got = take(queue, room, type, flags);
    number(name, got);
    if (got < 0) return;
    number("type", incoming.type);
    put(incoming.text, (word)got);
    text("\n");
}

static void queue_report(sword queue, sword self) {
    static struct queue_state state;
    number("stat", queue_control(queue, IPC_STATE, &state));
    number("mode", state.mode);
    number("owner", state.user == own_user() && state.creator == own_user() && state.group == own_group());
    number("count", (sword)state.count);
    number("bytes", (sword)state.bytes);
    number("capacity", (sword)state.capacity);
    number("sender", state.sender == 0 ? 0 : state.sender == self ? 1 : 2);
    number("receiver", state.receiver == 0 ? 0 : state.receiver == self ? 1 : 2);
    number("sent", state.sent != 0);
    number("received", state.received != 0);
    number("changed", state.changed != 0);
}

static void queue_names(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    int key = 0x5a000000 | (int)self;
    number("absent", queue_of(key, 0600));
    sword queue = queue_of(key, IPC_CREATE | 0600);
    number("made", queue >= 0);
    number("same", queue_of(key, 0) == queue);
    number("again", queue_of(key, IPC_CREATE | 0600) == queue);
    number("exclusive", queue_of(key, IPC_CREATE | IPC_EXCLUSIVE | 0600));
    number("other bits", queue_of(key, 0060) == queue);
    sword private = queue_of(0, 0600);
    number("private", private >= 0 && private != queue);
    queue_report(queue, self);
    number("removed", queue_control(queue, IPC_REMOVE, 0));
    number("removed again", queue_control(queue, IPC_REMOVE, 0));
    number("gone", queue_of(key, 0));
    number("gone send", post(queue, 1, "a", 1, 0));
    number("gone receive", take(queue, 8, 0, IPC_DONT_WAIT));
    sword next = queue_of(key, IPC_CREATE | 0600);
    number("new number", next >= 0 && next != queue);
    queue_control(next, IPC_REMOVE, 0);
    queue_control(private, IPC_REMOVE, 0);
    sword closed = queue_of(0, 0);
    number("closed send", post(closed, 1, "a", 1, 0));
    number("closed receive", take(closed, 8, 0, IPC_DONT_WAIT));
    number("closed stat", queue_control(closed, IPC_STATE, &incoming));
    number("closed removed", queue_control(closed, IPC_REMOVE, 0));
    number("no queue", post(-1, 1, "a", 1, 0));
    sword other = queue_of(0, 0600);
    number("command", queue_control(other, 99, 0));
    queue_control(other, IPC_REMOVE, 0);
}

static void queue_messages(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    sword queue = queue_of(0, 0600);
    number("zero type", post(queue, 0, "a", 1, 0));
    number("negative type", post(queue, -1, "a", 1, 0));
    number("too long", post(queue, 1, "a", 8193, 0));
    number("longest", post(queue, 1, "a", 8192, 0));
    number("unreadable", call4(CALL_MSGSND, (word)queue, 8, 4, 0));
    queue_report(queue, self);
    number("small room", take(queue, 8, 0, 0));
    number("cut", take(queue, 1, 0, MESSAGE_TRUNCATE));
    number("empty", take(queue, 8, 0, IPC_DONT_WAIT));
    number("nothing", post(queue, 1, "", 0, 0));
    taken("got nothing", queue, 0, 0, 0);
    post(queue, 5, "five", 4, 0);
    post(queue, 3, "three", 5, 0);
    post(queue, 7, "seven", 5, 0);
    post(queue, 3, "again", 5, 0);
    post(queue, 2, "two", 3, 0);
    queue_report(queue, self);
    taken("copy", queue, 16, 1, MESSAGE_COPY | IPC_DONT_WAIT);
    number("copy past", take(queue, 16, 5, MESSAGE_COPY | IPC_DONT_WAIT));
    number("copy waits", take(queue, 16, 0, MESSAGE_COPY));
    number("copy except", take(queue, 16, 0, MESSAGE_COPY | IPC_DONT_WAIT | MESSAGE_EXCEPT));
    taken("except", queue, 16, 5, MESSAGE_EXCEPT);
    taken("exact", queue, 16, 7, 0);
    number("missing", take(queue, 16, 9, IPC_DONT_WAIT));
    taken("lowest", queue, 16, -4, 0);
    taken("lowest again", queue, 16, -5, 0);
    taken("first", queue, 16, 0, 0);
    taken("last", queue, 16, 0, IPC_DONT_WAIT);
    number("unwritable", (post(queue, 1, "a", 1, 0), call5(CALL_MSGRCV, (word)queue, 8, 8, 0, 0)));
    number("lost", take(queue, 8, 0, IPC_DONT_WAIT));
    queue_control(queue, IPC_REMOVE, 0);
}

static void queue_settings(void) {
    static struct queue_state state;
    sword queue = queue_of(0, 0600);
    queue_control(queue, IPC_STATE, &state);
    state.capacity = 10;
    state.mode = 0400;
    number("set", queue_control(queue, IPC_SETTING, &state));
    number("read only send", post(queue, 1, "a", 1, 0));
    number("read only receive", take(queue, 8, 0, IPC_DONT_WAIT));
    state.mode = 0200;
    queue_control(queue, IPC_SETTING, &state);
    number("write only send", post(queue, 1, "abcdefgh", 8, IPC_DONT_WAIT));
    number("write only receive", take(queue, 8, 0, IPC_DONT_WAIT));
    number("write only stat", queue_control(queue, IPC_STATE, &state));
    number("full", post(queue, 1, "abc", 3, IPC_DONT_WAIT));
    number("fits", post(queue, 1, "ab", 2, IPC_DONT_WAIT));
    state.mode = 0600;
    queue_control(queue, IPC_SETTING, &state);
    for (int at = 0; at < 12; at++) {
        if (post(queue, 1, "", 0, IPC_DONT_WAIT)) {
            number("messages", at + 2);
            break;
        }
    }
    queue_control(queue, IPC_STATE, &state);
    state.capacity = 16385;
    number("raise", queue_control(queue, IPC_SETTING, &state));
    state.capacity = 16384;
    number("restore", queue_control(queue, IPC_SETTING, &state));
    state.user = (unsigned int)-1;
    number("no user", queue_control(queue, IPC_SETTING, &state));
    state.user = 0;
    number("give away", queue_control(queue, IPC_SETTING, &state));
    queue_control(queue, IPC_STATE, &state);
    number("still creator", state.user == 0 && state.creator == own_user());
    number("removed", queue_control(queue, IPC_REMOVE, 0));
    static int limits[8];
    number("limits", queue_control(0, IPC_LIMITS, limits) >= 0);
    number("largest", limits[2]);
    number("bytes limit", limits[3]);
    number("queues limit", limits[4]);
    number("info", queue_control(0, MESSAGE_LIMITS, limits) >= 0);
}

static void queue_state_by_place(void) {
    static struct queue_state state;
    static int limits[8];
    sword queue = queue_of(0, 0600);
    post(queue, 1, "abc", 3, 0);
    sword highest = queue_control(0, IPC_LIMITS, limits);
    int found = 0, any = 0;
    for (sword at = 0; at <= highest; at++) {
        if (queue_control(at, MESSAGE_STATE, &state) == queue) found = (int)state.count;
        if (queue_control(at, MESSAGE_ANY, &state) == queue) any = (int)state.bytes;
    }
    number("by place", found);
    number("by any", any);
    number("past", queue_control(32767, MESSAGE_STATE, &state));
    queue_control(queue, IPC_REMOVE, 0);
}

#ifndef __aarch64__
#ifdef __i386__
__asm__(".globl queue_restore\nqueue_restore:\n pop %eax\n mov $119, %eax\n int $0x80\n");
#else
__asm__(".globl queue_restore\nqueue_restore:\n mov $15, %eax\n syscall\n");
#endif
void queue_restore(void);
static void queue_caught(int signal) { (void)signal; }

// 中断される呼び出しをやり直す旗 (SA_RESTART) を付けて、SIGUSR1 を関数で受ける。
static void interrupted_waits(sword queue) {
    static struct queue_state state;
    sword child = fork_process();
    if (child == 0) {
        word action[5] = {(word)queue_caught, 0x10000000 | 0x04000000, (word)queue_restore, 0, 0};
        call4(CALL_SIGACTION, 10, (word)action, 0, 8);
        number("interrupted", take(queue, 16, 0, 0));
        queue_control(queue, IPC_STATE, &state);
        state.capacity = 0;
        queue_control(queue, IPC_SETTING, &state);
        number("interrupted send", post(queue, 1, "a", 1, 0));
        state.capacity = 16384;
        queue_control(queue, IPC_SETTING, &state);
        leave(0);
    }
    pause_for(50);
    call3(CALL_KILL, (word)child, 10, 0);
    pause_for(50);
    call3(CALL_KILL, (word)child, 10, 0);
    reap(child);
}
#endif

#ifdef __i386__
// i386 の古い呼び方: `ipc` にまとめた呼び出しと、番号の版を付けない形の構造体。
static sword multiplexed(word operation, word first, word second, word third, word at, word fifth) {
    sword answer;
    __asm__ volatile("push %%ebp\n mov %7, %%ebp\n int $0x80\n pop %%ebp" : "=a"(answer) : "a"(CALL_IPC), "b"(operation), "c"(first), "d"(second), "S"(third), "D"(at), "g"(fifth) : "memory");
    return answer;
}

static void queue_old_calls(void) {
    static unsigned short state[28];
    static unsigned int detailed[22];
    static struct { sword type; char text[8]; } old;
    sword queue = multiplexed(13, 0, 0600, 0, 0, 0);
    number("old made", queue >= 0);
    outgoing.type = 2;
    outgoing.text[0] = 'x', outgoing.text[1] = 'y', outgoing.text[2] = 'z';
    number("old send", multiplexed(11, (word)queue, 3, 0, (word)&outgoing, 0));
    number("old stat", multiplexed(14, (word)queue, IPC_STATE, 0, (word)state, 0));
    number("old mode", state[6]);
    number("old bytes", state[22]);
    number("old count", state[23]);
    number("old capacity", state[24]);
    number("new stat", multiplexed(14, (word)queue, IPC_STATE | IPC_STRUCTURE_64, 0, (word)detailed, 0));
    number("new count", (sword)detailed[16]);
    state[6] = 0640, state[24] = 100;
    number("old set", multiplexed(14, (word)queue, IPC_SETTING, 0, (word)state, 0));
    multiplexed(14, (word)queue, IPC_STATE | IPC_STRUCTURE_64, 0, (word)detailed, 0);
    number("set mode", (sword)(detailed[5] & 0777));
    number("set capacity", (sword)detailed[17]);
    word pointers[2] = {(word)&old, 2};
    number("old receive", multiplexed(12, (word)queue, 8, 0, (word)pointers, 0));
    number("old type", old.type);
    outgoing.type = 2;
    multiplexed(11, (word)queue, 3, 0, (word)&outgoing, 0);
    number("versioned receive", multiplexed(12 | 1 << 16, (word)queue, 8, 0, (word)&old, 2));
    number("unknown operation", multiplexed(99, 0, 0, 0, 0, 0));
    number("removed with version", call3(CALL_MSGCTL, (word)queue, IPC_REMOVE | IPC_STRUCTURE_64, 0));
    number("set with version", call3(CALL_MSGCTL, (word)queue, IPC_SETTING | IPC_STRUCTURE_64, (word)detailed));
    number("stat with version", call3(CALL_MSGCTL, (word)queue, IPC_STATE | IPC_STRUCTURE_64, (word)detailed) == queue);
    number("old removed", multiplexed(14, (word)queue, IPC_REMOVE, 0, 0, 0));
}
#endif

// 待つ受け取りと送りが、相手と削除とシグナルで終わる。
static void queue_waits(void) {
    static struct queue_state state;
    sword queue = queue_of(0, 0600);
    sword child = fork_process();
    if (child == 0) {
        taken("child got", queue, 16, 4, 0);
        // (親が通数を数える前に、残りを受け取らない)
        pause_for(20);
        taken("child then", queue, 16, 0, 0);
        number("child removed", take(queue, 16, 0, 0));
        leave(0);
    }
    pause_for(50);
    post(queue, 3, "kept", 4, 0);
    pause_for(50);
    post(queue, 4, "handed", 6, 0);
    queue_control(queue, IPC_STATE, &state);
    // (親は、子が終わるまで書かない)
    sword left = (sword)state.count;
    pause_for(50);
    queue_control(queue, IPC_REMOVE, 0);
    reap(child);
    number("handed over", left);

    queue = queue_of(0, 0600);
    queue_control(queue, IPC_STATE, &state);
    state.capacity = 4;
    queue_control(queue, IPC_SETTING, &state);
    post(queue, 1, "abcd", 4, 0);
    child = fork_process();
    if (child == 0) {
        number("child sent", post(queue, 2, "ef", 2, 0));
        number("child blocked", post(queue, 3, "ghij", 4, 0));
        leave(0);
    }
    pause_for(50);
    sword room = take(queue, 16, 0, 0);
    pause_for(50);
    queue_control(queue, IPC_REMOVE, 0);
    reap(child);
    number("made room", room);

    queue = queue_of(0, 0600);
#ifndef __aarch64__
    interrupted_waits(queue);
#endif
    child = fork_process();
    if (child == 0) {
        take(queue, 16, 0, 0);
        leave(1);
    }
    pause_for(50);
    call3(CALL_KILL, (word)child, 9, 0);
    reap(child);
    post(queue, 1, "after", 5, IPC_DONT_WAIT);
    queue_control(queue, IPC_STATE, &state);
    number("nobody waits", (sword)state.count);
    queue_control(queue, IPC_REMOVE, 0);
}

static void message_queues(void) {
    queue_names();
    queue_messages();
    queue_settings();
    queue_state_by_place();
    queue_waits();
#ifdef __i386__
    queue_old_calls();
#endif
}
