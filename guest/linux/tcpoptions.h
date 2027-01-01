// TCP の設定 (`IPPROTO_TCP` の階層) の場面。process.c が取り込む。

static sword six(word number, word a, word b, word c, word d, word e, word f);

static void tcp_got(const char *name, sword fd, word option, int room) {
    static int answer[2], size;
    answer[0] = 0x55555555, answer[1] = 0x55555555, size = room;
    put(name, length(name));
    put("\n", 1);
    number("got", six(CALL_GETSOCKOPT, (word)fd, 6, option, (word)answer, (word)&size, 0));
    number("length", size);
    number("value", answer[0]);
}

static void tcp_put(const char *name, sword fd, word option, int value, int size) {
    static int given;
    given = value;
    number(name, six(CALL_SETSOCKOPT, (word)fd, 6, option, (word)&given, (word)size, 0));
}

static void tcp_all(sword fd) {
    tcp_got("nodelay", fd, 1, 4);
    tcp_got("idle", fd, 4, 4);
    tcp_got("interval", fd, 5, 4);
    tcp_got("probes", fd, 6, 4);
}

// 知らない階層。internet のソケットは、設定を書くと ENOPROTOOPT、聞くと EOPNOTSUPP。IPv4 のソケットの IPPROTO_IPV6 もこれ。
static void foreign_levels(sword fd, word own) {
    static int value, size;
    static const word levels[] = {6, 17, 41, 99};
    for (int index = 0; index < 4; index++) {
        if (levels[index] == own) continue;
        number("level", (sword)levels[index]);
        value = 0, size = 4;
        number("set", six(CALL_SETSOCKOPT, (word)fd, levels[index], 26, (word)&value, 4, 0));
        number("got", six(CALL_GETSOCKOPT, (word)fd, levels[index], 26, (word)&value, (word)&size, 0));
        number("unread", six(CALL_SETSOCKOPT, (word)fd, levels[index], 26, 1, 4, 0));
    }
}

static void tcp_options(void) {
    sword fd = call3(CALL_SOCKET, 2, 1, 0);
    tcp_all(fd);
    tcp_put("on", fd, 1, 5, 4);
    tcp_got("nodelay", fd, 1, 4);
    tcp_put("off", fd, 1, 0, 4);
    tcp_got("nodelay", fd, 1, 4);
    tcp_put("negative on", fd, 1, -1, 4);
    tcp_got("nodelay", fd, 1, 4);
    tcp_put("short", fd, 1, 1, 2);
    tcp_put("long", fd, 1, 1, 8);
    for (word option = 4; option <= 6; option++) {
        tcp_put("zero", fd, option, 0, 4);
        tcp_put("negative", fd, option, -1, 4);
        tcp_put("one", fd, option, 1, 4);
        tcp_put("count top", fd, option, 127, 4);
        tcp_put("past count", fd, option, 128, 4);
        tcp_put("time top", fd, option, 32767, 4);
        tcp_put("past time", fd, option, 32768, 4);
        tcp_put("short", fd, option, 3, 2);
    }
    tcp_all(fd);
    tcp_got("one byte", fd, 4, 1);
    tcp_got("two bytes", fd, 4, 2);
    tcp_got("wide", fd, 4, 100);
    tcp_got("empty", fd, 4, 0);
    tcp_got("negative room", fd, 4, -1);
    number("unreadable", six(CALL_SETSOCKOPT, (word)fd, 6, 1, 1, 4, 0));

    sword datagram = call3(CALL_SOCKET, 2, 2, 0);
    tcp_put("datagram", datagram, 1, 1, 4);
    tcp_got("datagram", datagram, 1, 4);
    foreign_levels(fd, 6);
    foreign_levels(datagram, 17);
    sword local = call3(CALL_SOCKET, 1, 1, 0);
    tcp_put("local", local, 1, 1, 4);
    tcp_got("local", local, 1, 4);

    sword netlink = call3(CALL_SOCKET, 16, 3, 0);
    tcp_put("netlink", netlink, 1, 1, 4);
    tcp_got("netlink", netlink, 1, 4);

    // 受け付けた側は、待ち受けの設定を引き継ぐ。
    static unsigned char where[16] = {2, 0, 0, 0, 127, 0, 0, 1};
    static unsigned size = 16;
    sword server = call3(CALL_SOCKET, 2, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)where, 16));
    number("name", call3(CALL_GETSOCKNAME, (word)server, (word)where, (word)&size));
    tcp_put("server nodelay", server, 1, 1, 4);
    tcp_put("server idle", server, 4, 100, 4);
    number("listen", call3(CALL_LISTEN, (word)server, 4, 0));
    sword client = call3(CALL_SOCKET, 2, 1, 0);
    number("connect", call3(CALL_CONNECT, (word)client, (word)where, 16));
    tcp_put("later", server, 5, 9, 4);
    sword accepted = call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    tcp_all(accepted);
    tcp_all(client);
}
