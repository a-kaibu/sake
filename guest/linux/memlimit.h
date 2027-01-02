// メモリの大きさの上限 (`RLIMIT_AS`・`RLIMIT_DATA`) の場面。process.c が取り込む。

static sword six(word number, word a, word b, word c, word d, word e, word f);

#ifdef __aarch64__
enum { CALL_MAP = 222, CALL_MOVE_BREAK = 214, CALL_REMAP = 216, CALL_UNMAP = 215, CALL_PROTECT = 226 };
#elif defined(__x86_64__)
enum { CALL_MAP = 9, CALL_MOVE_BREAK = 12, CALL_REMAP = 25, CALL_UNMAP = 11, CALL_PROTECT = 10 };
#else
enum { CALL_MAP = 192, CALL_MOVE_BREAK = 45, CALL_REMAP = 163, CALL_UNMAP = 91, CALL_PROTECT = 125 };
#endif

enum { LIMIT_DATA = 2, LIMIT_SPACE = 9, MEGA = 1 << 20 };

static sword anonymous(word at, word len, word prot, word flags) { return six(CALL_MAP, at, len, prot, flags | 0x20, (word)-1, 0); }

// 番地は実行ごとに違うので、失敗の番号か 0 にする。
static sword mapped_at(sword answer) { return (word)answer > (word)-4096 ? answer : 0; }

static sword grown(word by) {
    word now = (word)call3(CALL_MOVE_BREAK, 0, 0, 0);
    word then = (word)call3(CALL_MOVE_BREAK, now + by, 0, 0);
    if (then != now) call3(CALL_MOVE_BREAK, now, 0, 0);
    return then != now;
}

static void space_limit(unsigned long long hard) {
    number("set", set_limit(LIMIT_SPACE, 200 * MEGA, hard));
    sword first = anonymous(0, 100 * MEGA, 3, 2);
    number("within", mapped_at(first));
    number("past", mapped_at(anonymous(0, 150 * MEGA, 3, 2)));
    number("unreadable", mapped_at(anonymous(0, 150 * MEGA, 0, 2)));
    number("shared", mapped_at(anonymous(0, 150 * MEGA, 3, 1)));
    number("replace", mapped_at(anonymous((word)first, 100 * MEGA, 3, 2 | 0x10)));
    number("break past", grown(150 * MEGA));
    number("break within", grown(50 * MEGA));
    number("move past", mapped_at(six(CALL_REMAP, (word)first, 100 * MEGA, 250 * MEGA, 1, 0, 0)));
    number("move within", mapped_at(six(CALL_REMAP, (word)first, 100 * MEGA, 90 * MEGA, 1, 0, 0)));
    number("lower", set_limit(LIMIT_SPACE, 4096, hard));
    number("kept", call3(CALL_PROTECT, (word)first, 4096, 1));
    number("none left", mapped_at(anonymous(0, 4096, 3, 2)));
    number("replace below", mapped_at(anonymous((word)first, 4096, 3, 2 | 0x10)));
    number("shrink below", mapped_at(six(CALL_REMAP, (word)first, 90 * MEGA, 80 * MEGA, 1, 0, 0)));
    number("break below", grown(4096));
    number("unmap", call3(CALL_UNMAP, (word)first, 80 * MEGA, 0));
    if (fork_process() == 0) {
        number("child", mapped_at(anonymous(0, 4096, 3, 2)));
        leave(0);
    }
    reap(-1);
}

static void data_limit(unsigned long long hard) {
    number("set", set_limit(LIMIT_DATA, 200 * MEGA, hard));
    sword first = anonymous(0, 100 * MEGA, 3, 2);
    number("within", mapped_at(first));
    number("past", mapped_at(anonymous(0, 150 * MEGA, 3, 2)));
    sword reading = anonymous(0, 150 * MEGA, 1, 2);
    number("reading", mapped_at(reading));
    number("open", call3(CALL_PROTECT, (word)reading, 150 * MEGA, 3));
    number("shared", mapped_at(anonymous(0, 150 * MEGA, 3, 1)));
    number("unreserved", mapped_at(anonymous(0, 150 * MEGA, 3, 2 | 0x4000)));
    number("break past", grown(150 * MEGA));
    number("break within", grown(50 * MEGA));
    number("close", call3(CALL_PROTECT, (word)first, 100 * MEGA, 1));
    number("after close", grown(150 * MEGA));
    number("move past", mapped_at(six(CALL_REMAP, (word)first, 100 * MEGA, 250 * MEGA, 1, 0, 0)));
    number("lower", set_limit(LIMIT_DATA, 0, hard));
    number("none left", mapped_at(anonymous(0, 4096, 3, 2)));
    number("read left", mapped_at(anonymous(0, 4096, 1, 2)));
    number("break below", grown(4096));
    number("small", set_limit(LIMIT_DATA, 4096, hard));
    number("small refuses", mapped_at(anonymous(0, 4096, 3, 2)));
    number("lower hard", set_limit(LIMIT_DATA, 0, 50 * MEGA));
    number("over hard", mapped_at(anonymous(0, 60 * MEGA, 3, 2)));
    number("under hard", mapped_at(anonymous(0, 4096, 3, 2)));
    number("static", set_limit(LIMIT_DATA, 50 * MEGA, 50 * MEGA));
    number("break hard", grown(60 * MEGA));
    // ヒープは、プログラムの内容を置いたデータの大きさと合わせて数える。
    set_limit(LIMIT_DATA, 40 * MEGA, 50 * MEGA);
    word room = 0, most = 40 * MEGA;
    while (room < most) {
        word middle = (room + most + 1) / 2;
        if (grown(middle)) room = middle;
        else most = middle - 1;
    }
    number("break room", room);
}

static void memory_limit(void) {
    unsigned long long space = got_limit(LIMIT_SPACE).hard, data = got_limit(LIMIT_DATA).hard;
    number("unlimited", got_limit(LIMIT_SPACE).soft == ~0ULL && got_limit(LIMIT_DATA).soft == ~0ULL);
    if (fork_process() == 0) {
        space_limit(space);
        leave(0);
    }
    reap(-1);
    if (fork_process() == 0) {
        data_limit(data);
        leave(0);
    }
    reap(-1);
    // 上限の中に収まらないスタックは伸びない。
    if (fork_process() == 0) {
        set_limit(LIMIT_SPACE, MEGA, space);
        number("deep", dig(1024));
        leave(0);
    }
    reap(-1);
    // 実行の先のプログラムが上限に収まらないとき。
    if (fork_process() == 0) {
        set_limit(LIMIT_SPACE, 4096, space);
        run_placed();
        leave(1);
    }
    reap(-1);
    if (fork_process() == 0) {
        set_limit(LIMIT_DATA, 4096, data);
        run_placed();
        leave(1);
    }
    reap(-1);
}
