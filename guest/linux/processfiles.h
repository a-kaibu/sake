// `/proc/<番号>` の、cgroup と statm と、Linux に無い名前。caught.c が threaddirs.h の後に取り込む。メモリの量は機械ごとに
// 違うので、欄の数と、量の大小だけを書く。

// 番号の上限、CPU 時間の時計、標準出力の状態の旗。
static void running_basics(void) {
    sword got = read_file("/proc/sys/kernel/pid_max");
    word most = 0;
    for (sword at = 0; at < got && seen_text[at] >= '0' && seen_text[at] <= '9'; at++) most = most * 10 + (word)(seen_text[at] - '0');
    line("numbers reach", most >= 32768);
    static word before[2], after[2];
    for (word clock = 2; clock <= 3; clock++) {
        line("cpu clock", (word)call3(SYS_clock_gettime, clock, (word)before, 0));
        for (volatile word spin = 0; spin < 100000; spin++) {}
        call3(SYS_clock_gettime, clock, (word)after, 0);
        line("cpu clock moves on", after[0] > before[0] || (after[0] == before[0] && after[1] >= before[1]));
    }
    word flags = (word)call3(SYS_fcntl, 1, 3, 0);
    line("output nonblocking", (word)call3(SYS_fcntl, 1, 4, flags | 04000));
    line("output flag kept", ((word)call3(SYS_fcntl, 1, 3, 0) & 04000) != 0);
    call3(SYS_fcntl, 1, 4, flags);
}

static void process_files(void) {
    running_basics();
    if (!readable()) return;
    // cgroup v1 も持つ機械は行が増えるので、v2 の根の行があるかだけを書く。
    sword got = read_file("/proc/self/cgroup");
    int unified = 0;
    for (sword at = 0; at + 4 <= got; at++) {
        if (begins(seen_text + at, "0::/")) unified = 1;
    }
    line("unified", (word)unified);
    got = read_file("/proc/self/statm");
    word fields = 0;
    static word values[7];
    word value = 0;
    for (sword at = 0; at < got; at++) {
        if (seen_text[at] >= '0' && seen_text[at] <= '9') {
            value = value * 10 + (word)(seen_text[at] - '0');
        } else {
            if (fields < 7) values[fields] = value;
            fields++;
            value = 0;
        }
    }
    line("fields", fields);
    line("resident within size", values[1] <= values[0]);
    line("shared within resident", values[2] <= values[1]);
    line("some size", values[0] > 0 && values[1] > 0);
    line("no library", values[4]);
    line("no dirty", values[6]);
    line("no terminal name", (word)read_file("/proc/self/ctty"));
    line("init cgroup", read_file("/proc/1/cgroup") > 0);
    line("init statm", read_file("/proc/1/statm") > 0);
}
