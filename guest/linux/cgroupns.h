// cgroup の名前空間の場面。process.c が timens.h の後に取り込む。始めの名前空間の制御グループの道は機械で替わるので、
// 新しい名前空間に入った後の、cgroup v2 の行だけを書く。

// `/proc/self/cgroup` の `0::` の行。
static void cgroupns_line(const char *title) {
    const char *text = timens_text("/proc/self/cgroup");
    while (*text && !(text[0] == '0' && text[1] == ':' && text[2] == ':')) {
        while (*text && *text != '\n') text++;
        if (*text) text++;
    }
    word count = 0;
    while (text[count] && text[count] != '\n') count++;
    put(title, length(title));
    put(" ", 1);
    put(text, count);
    put("\n", 1);
}

static void cgroupns_link(char *out) { timens_link("/proc/self/ns/cgroup", out); }

static void cgroupns_scene(void) {
    static char first[64], made[64], own[64];
    cgroupns_link(first);
    number("without user", call3(CALL_UNSHARE, NEW_CGROUP, 0, 0));
    sword pid = fork_process();
    if (pid == 0) {
        number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_CGROUP, 0, 0));
        cgroupns_link(made);
        number("new", !same(made, first) && made[0] == 'c' && made[6] == ':');
        cgroupns_line("own");
        int ready[2] = {-1, -1}, go[2] = {-1, -1};
        char byte = 0;
        call3(CALL_PIPE, (word)ready, 0, 0);
        call3(CALL_PIPE, (word)go, 0, 0);
        sword child = fork_process();
        if (child == 0) {
            call3(CALL_CLOSE, (word)go[1], 0, 0);
            cgroupns_link(own);
            number("inherited", same(own, made));
            number("child unshare", call3(CALL_UNSHARE, NEW_CGROUP, 0, 0));
            cgroupns_link(own);
            number("child new", !same(own, made));
            call3(SYS_write, (word)ready[1], (word)&byte, 1);
            call3(SYS_read, (word)go[0], (word)&byte, 1);
            leave(0);
        }
        call3(SYS_read, (word)ready[0], (word)&byte, 1);
        sword held = setns_open(child, "cgroup");
        call3(CALL_CLOSE, (word)go[1], 0, 0);
        reap(child);
        number("join", set_ns(held, NEW_CGROUP));
        cgroupns_link(own);
        number("joined", !same(own, made) && !same(own, first));
        cgroupns_line("joined");
        call3(CALL_CLOSE, (word)held, 0, 0);
        leave(0);
    }
    reap(pid);
    cgroupns_link(own);
    number("parent stays", same(own, first));
}
