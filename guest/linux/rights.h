// 記述子の受け渡し (`SCM_RIGHTS`) の場面。process.c が取り込む。

static sword six(word number, word a, word b, word c, word d, word e, word f);

struct passed_header {
    word name, name_length, table, count, control, control_length, flags;
};

struct passed_control {
    word length;
    int level, type;
    int fds[8];
};

static struct passed_control carried;

// `fds` を `text` に添えて送る。
static void pass(sword socket, const char *text, const int *fds, int count) {
    static word piece[2];
    static struct passed_header header;
    piece[0] = (word)text, piece[1] = length(text);
    carried.length = sizeof(word) + 8 + 4 * (word)count, carried.level = 1, carried.type = 1;
    for (int i = 0; i < count; i++) carried.fds[i] = fds[i];
    header = (struct passed_header){0, 0, (word)piece, 1, (word)&carried, carried.length, 0};
    number("sent", six(CALL_SENDMSG, (word)socket, (word)&header, 0, 0, 0, 0));
}

// 補助の内容の置き場 `room` で受けて、書かれたことを言う。届いた記述子の数を返す。
static int receive_passed(sword socket, word room, int size, word flags) {
    static char data[64];
    static word piece[2];
    static struct passed_header header;
    piece[0] = (word)data, piece[1] = (word)size;
    for (int i = 0; i < 8; i++) carried.fds[i] = -1;
    carried.length = 0, carried.level = carried.type = 0;
    header = (struct passed_header){0, 0, (word)piece, 1, (word)&carried, room, 0};
    sword got = six(CALL_RECVMSG, (word)socket, (word)&header, flags, 0, 0, 0);
    number("got", got);
    put(data, got > 0 ? (word)got : 0);
    put("\n", 1);
    number("control", header.control_length);
    number("flags", header.flags);
    int count = header.control_length ? (int)((carried.length - sizeof(word) - 8) / 4) : 0;
    number("length", carried.length);
    number("level", carried.level);
    number("type", carried.type);
    for (int i = 0; i < count; i++) number("fd", carried.fds[i]);
    return count;
}

static void say_through(int fd) {
    number("wrote", call3(CALL_WRITE, (word)fd, (word) "through\n", 8));
    number("closed", call3(CALL_CLOSE, (word)fd, 0, 0));
}

static void read_all(sword fd) {
    static char buffer[64];
    sword got = call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer);
    number("read", got);
    put(buffer, got > 0 ? (word)got : 0);
}

static void rights(void) {
    static int ends[2], pipes[2];
    number("pair", call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends));
    number("pipe", call3(CALL_PIPE, (word)pipes, 0, 0));
    int both[2];
    both[0] = pipes[1], both[1] = pipes[0];
    // 一つ渡して、閉じた後も使える。
    pass(ends[0], "one", both, 1);
    number("closed", call3(CALL_CLOSE, (word)pipes[1], 0, 0));
    int count = receive_passed(ends[1], sizeof carried, 64, 0);
    if (count == 1) say_through(carried.fds[0]);
    read_all(pipes[0]);
    // 書く側は全て閉じたので、終わり。
    read_all(pipes[0]);
    number("again", call3(CALL_PIPE, (word)pipes, 0, 0));
    both[0] = pipes[1], both[1] = pipes[0];
    // 記述子を運ぶ塊で、読みは区切れる。
    number("before", call3(CALL_WRITE, (word)ends[0], (word) "before ", 7));
    pass(ends[0], "with", both, 2);
    number("after", call3(CALL_WRITE, (word)ends[0], (word) " after", 6));
    count = receive_passed(ends[1], sizeof carried, 64, 0x40000000);
    for (int i = 0; i < count; i++) number("close on exec", call3(CALL_FCNTL, (word)carried.fds[i], 1, 0));
    for (int i = 0; i < count; i++) number("closed", call3(CALL_CLOSE, (word)carried.fds[i], 0, 0));
    receive_passed(ends[1], sizeof carried, 64, 0);
    // 少しだけ読んでも、記述子は届く。残りには付かない。
    pass(ends[0], "partial", both, 1);
    count = receive_passed(ends[1], sizeof carried, 3, 0);
    for (int i = 0; i < count; i++) number("closed", call3(CALL_CLOSE, (word)carried.fds[i], 0, 0));
    receive_passed(ends[1], sizeof carried, 64, 0);
    // 置き場が足りなければ、入るだけ。
    pass(ends[0], "cut", both, 2);
    count = receive_passed(ends[1], sizeof(word) + 12, 64, 0);
    for (int i = 0; i < count; i++) number("closed", call3(CALL_CLOSE, (word)carried.fds[i], 0, 0));
    pass(ends[0], "header", both, 2);
    receive_passed(ends[1], sizeof(word) + 8, 64, 0);
    pass(ends[0], "none", both, 2);
    receive_passed(ends[1], 0, 64, 0);
    // `read` は受け取れずに閉じる。
    pass(ends[0], "plain", both, 1);
    number("closed", call3(CALL_CLOSE, (word)pipes[1], 0, 0));
    read_all(ends[1]);
    put("\n", 1);
    read_all(pipes[0]);
    // 開いていない記述子は渡せない。
    both[0] = 99;
    pass(ends[0], "bad", both, 1);
    // 読まれないまま閉じれば、渡した側も閉じる。
    number("third", call3(CALL_PIPE, (word)pipes, 0, 0));
    both[0] = pipes[1];
    pass(ends[0], "lost", both, 1);
    number("closed", call3(CALL_CLOSE, (word)pipes[1], 0, 0));
    number("closed", call3(CALL_CLOSE, (word)ends[1], 0, 0));
    read_all(pipes[0]);
}
