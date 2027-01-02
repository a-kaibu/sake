// `SO_REUSEPORT` (15) の組。同じ port を持ち、接続と伝文を分け合う。

// `fd` に組へ入る頼みをする。
static void grouped(sword fd) { asking("join", fd, 15, 1, 4); }

// 待たずに受け付けて、受け付けたかを返す。
static int took(int server) {
    sword end = call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    if (end < 0) return 0;
    call3(CALL_CLOSE, (word)end, 0, 0);
    return 1;
}

static int streaming(void) { return (int)call3(CALL_SOCKET, 2, 1 | 04000, 0); }

static void arrived(const char *name, int fd) {
    static char buffer[16];
    sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, sizeof buffer, 0x40, 0, 0);
    number(name, got);
}

static void internet_balance(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int a = streaming(), b = streaming(), c = streaming();
    setting("unset", a, 15);
    asking("short", a, 15, 1, 1);
    asking("two", a, 15, 2, 4);
    setting("set", a, 15);
    asking("zero", a, 15, 0, 4);
    setting("cleared", a, 15);
    static int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    asking("unix", ends[0], 15, 1, 4);
    asking("unix zero", ends[0], 15, 0, 4);
    grouped(a);
    internet_bound("first", a, 2, 0x7F000001, PORT(27950), 16);
    internet_bound("outsider", b, 2, 0x7F000001, PORT(27950), 16);
    grouped(b);
    internet_bound("member", b, 2, 0x7F000001, PORT(27950), 16);
    number("first listen", call3(CALL_LISTEN, (word)a, 8, 0));
    number("second listen", call3(CALL_LISTEN, (word)b, 8, 0));
    internet_bound("late outsider", c, 2, 0x7F000001, PORT(27950), 16);
    asking("reuse address", c, 2, 1, 4);
    internet_bound("address only", c, 2, 0x7F000001, PORT(27950), 16);
    int client = (int)call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("client bound", client, 2, 0x7F000001, PORT(27951), 16);
    number("connect", dialled(client, 0x7F000001, PORT(27950)));
    number("taken by one", took(a) + took(b));
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)a, 0, 0);
    int next = (int)call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("next bound", next, 2, 0x7F000001, PORT(27952), 16);
    number("connect", dialled(next, 0x7F000001, PORT(27950)));
    number("taken by the rest", took(b));
    call3(CALL_CLOSE, (word)next, 0, 0);
    call3(CALL_CLOSE, (word)b, 0, 0);
    call3(CALL_CLOSE, (word)c, 0, 0);
    // (持った後の頼みも効く)
    int d = streaming(), e = streaming();
    asking("reuse address", d, 2, 1, 4);
    asking("reuse address", e, 2, 1, 4);
    internet_bound("first", d, 2, 0x7F000001, PORT(27953), 16);
    internet_bound("second", e, 2, 0x7F000001, PORT(27953), 16);
    grouped(d);
    number("first listen", call3(CALL_LISTEN, (word)d, 8, 0));
    number("one sided listen", call3(CALL_LISTEN, (word)e, 8, 0));
    grouped(e);
    number("both sided listen", call3(CALL_LISTEN, (word)e, 8, 0));
    call3(CALL_CLOSE, (word)d, 0, 0);
    call3(CALL_CLOSE, (word)e, 0, 0);
    // (伝文)
    int f = (int)call3(CALL_SOCKET, 2, 2, 0), g = (int)call3(CALL_SOCKET, 2, 2, 0), h = (int)call3(CALL_SOCKET, 2, 2, 0);
    int sender = (int)call3(CALL_SOCKET, 2, 2, 0);
    internet_bound("sender", sender, 2, 0x7F000001, PORT(27955), 16);
    grouped(f);
    internet_bound("first", f, 2, 0x7F000001, PORT(27954), 16);
    asking("reuse address", g, 2, 1, 4);
    internet_bound("address only", g, 2, 0x7F000001, PORT(27954), 16);
    grouped(g);
    internet_bound("member", g, 2, 0x7F000001, PORT(27954), 16);
    number("sent", posted(sender, "x", 1, 0x7F000001, PORT(27954)));
    char one[2];
    sword first = six(CALL_RECVFROM, (word)f, (word)one, 2, 0x40, 0, 0);
    sword second = six(CALL_RECVFROM, (word)g, (word)one, 2, 0x40, 0, 0);
    number("reached one", (first == 1) + (second == 1));
    number("connect", dialled(g, 0x7F000001, PORT(27955)));
    number("sent", posted(sender, "y", 1, 0x7F000001, PORT(27954)));
    arrived("connected takes", g);
    arrived("others wait", f);
    grouped(h);
    internet_bound("third", h, 2, 0x7F000001, PORT(27954), 16);
    call3(CALL_CLOSE, (word)f, 0, 0);
    call3(CALL_CLOSE, (word)g, 0, 0);
    call3(CALL_CLOSE, (word)h, 0, 0);
    call3(CALL_CLOSE, (word)sender, 0, 0);
}
