// CPU の時間の上限 (`RLIMIT_CPU`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_READ_LIMIT = 261 };
#elif defined(__x86_64__)
enum { CALL_READ_LIMIT = 302 };
#else
enum { CALL_READ_LIMIT = 261, CALL_READ_LIMIT32 = 340 };
#endif

struct cpu_limit { unsigned long long soft, hard; };

static void own_cpu_limit(struct cpu_limit *limit) {
#ifndef __i386__
    call4(CALL_READ_LIMIT, 0, 0, 0, (word)limit);
#else
    call4(CALL_READ_LIMIT32, 0, 0, 0, (word)limit);
#endif
}

static void warned(int signal) {
    struct cpu_limit limit;
    own_cpu_limit(&limit);
    number("signal", signal);
    number("soft", (sword)limit.soft);
    number("hard", (sword)limit.hard);
}

static void catch_warnings(void) {
#if defined(__i386__) || defined(__x86_64__)
    static word action[5];
    action[0] = (word)warned, action[1] = 0x04000000, action[2] = (word)queue_restore;
#else
    static unsigned long long action[4];
    action[0] = (word)warned;
#endif
    call4(CALL_SIGACTION, 24, (word)action, 0, 8);
}

// 上限を `soft`・`hard` にした子を、止められるまで回し、終わり方を書く。
static void spun_under(word soft, word hard, int caught) {
    sword child = fork_process();
    if (child == 0) {
        struct cpu_limit limit = {soft, hard};
        if (caught) catch_warnings();
        number("set", set_limit(0, soft, hard));
        // (今の上限が 0 なら、読む前にシグナルが届くかは時刻による)
        if (soft) {
            own_cpu_limit(&limit);
            number("soft", (sword)limit.soft);
        }
        for (volatile unsigned long long spin = 0;; spin++) {}
    }
    reap(child);
}

static void cpu_limits(void) {
    spun_under(1, 2, 1);
    spun_under(0, 1, 1);
    spun_under(1, 3, 0);
    spun_under(1, 1, 1);
}
