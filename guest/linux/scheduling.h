// 順番の決め方と優先度を問うか替える場面。limits.h の終わりから含める。

#ifdef __aarch64__
enum { CALL_SCHED_SETPARAM = 118, CALL_SCHED_SETSCHEDULER = 119, CALL_SCHED_GETSCHEDULER = 120, CALL_SCHED_GETPARAM = 121, CALL_SCHED_MAX = 125, CALL_SCHED_MIN = 126 };
#elif defined(__x86_64__)
enum { CALL_SCHED_SETPARAM = 142, CALL_SCHED_SETSCHEDULER = 144, CALL_SCHED_GETSCHEDULER = 145, CALL_SCHED_GETPARAM = 143, CALL_SCHED_MAX = 146, CALL_SCHED_MIN = 147 };
#else
enum { CALL_SCHED_SETPARAM = 154, CALL_SCHED_GETPARAM = 155, CALL_SCHED_SETSCHEDULER = 156, CALL_SCHED_GETSCHEDULER = 157, CALL_SCHED_MAX = 159, CALL_SCHED_MIN = 160 };
#endif

static void scheduling_policies(void) {
    static const int policies[] = {0, 1, 2, 3, 5, 6, 4, -1, 99};
    for (unsigned i = 0; i < sizeof policies / sizeof policies[0]; i++) {
        number("highest", call3(CALL_SCHED_MAX, (word)policies[i], 0, 0));
        number("lowest", call3(CALL_SCHED_MIN, (word)policies[i], 0, 0));
    }
    if (fork_process() == 0) {
        if (call3(CALL_GETUID, 0, 0, 0) == 0) number("leave root", call3(CALL_SETRESUID, 65534, 65534, 65534));
        static int priority = 7;
        static int one = 1;
        static int none;
        number("policy", call3(CALL_SCHED_GETSCHEDULER, 0, 0, 0));
        number("policy negative", call3(CALL_SCHED_GETSCHEDULER, (word)-1, 0, 0));
        number("policy nobody", call3(CALL_SCHED_GETSCHEDULER, 0x7fffffff, 0, 0));
        number("parameter", call3(CALL_SCHED_GETPARAM, 0, (word)&priority, 0));
        number("priority", priority);
        number("parameter nowhere", call3(CALL_SCHED_GETPARAM, 0, 0, 0));
        number("parameter closed", call3(CALL_SCHED_GETPARAM, 0, 16, 0));
        number("parameter nobody", call3(CALL_SCHED_GETPARAM, 0x7fffffff, (word)&priority, 0));
        number("set same", call3(CALL_SCHED_SETPARAM, 0, (word)&none, 0));
        number("set one", call3(CALL_SCHED_SETPARAM, 0, (word)&one, 0));
        number("set nowhere", call3(CALL_SCHED_SETPARAM, 0, 0, 0));
        number("set closed", call3(CALL_SCHED_SETPARAM, 0, 16, 0));
        number("normal", call3(CALL_SCHED_SETSCHEDULER, 0, 0, (word)&none));
        number("normal with priority", call3(CALL_SCHED_SETSCHEDULER, 0, 0, (word)&one));
        number("fifo", call3(CALL_SCHED_SETSCHEDULER, 0, 1, (word)&one));
        number("fifo without priority", call3(CALL_SCHED_SETSCHEDULER, 0, 1, (word)&none));
        number("unknown", call3(CALL_SCHED_SETSCHEDULER, 0, 4, (word)&none));
        number("deadline", call3(CALL_SCHED_SETSCHEDULER, 0, 6, (word)&none));
        number("negative", call3(CALL_SCHED_SETSCHEDULER, 0, (word)-1, (word)&none));
        number("set for nobody", call3(CALL_SCHED_SETSCHEDULER, 0x7fffffff, 0, (word)&none));
        number("set for other", call3(CALL_SCHED_SETSCHEDULER, 1, 0, (word)&none));
        leave(0);
    }
    reap(-1);
}
