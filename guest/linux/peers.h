// ソケットの相手の資格 (`SO_PEERCRED`) の場面。process.c が取り込む。番号は機械で替わるので、誰のものかを書く。

static sword six(word number, word a, word b, word c, word d, word e, word f);

static void peer_of(const char *name, sword fd, sword other, int room) {
    static unsigned answer[4];
    static int size;
    answer[0] = answer[1] = answer[2] = answer[3] = 77, size = room;
    put(name, length(name));
    put("\n", 1);
    number("got", six(CALL_GETSOCKOPT, (word)fd, 1, 17, (word)answer, (word)&size, 0));
    number("length", size);
    number("none", answer[0] == 0);
    number("self", answer[0] == (unsigned)call3(CALL_GETPID, 0, 0, 0));
    number("other", other > 0 && answer[0] == (unsigned)other);
    number("user", answer[1] == (unsigned)call3(CALL_GETUID, 0, 0, 0));
    number("no user", answer[1] == 0xffffffffu);
    number("group kept", answer[2] == 77);
    number("no group", answer[2] == 0xffffffffu);
    number("rest", answer[3]);
}

static void peer_credentials(void) {
    static int ends[2];
    static const char where[] = "\1\0\0sake-peers";
    number("pair", call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends));
    peer_of("first", ends[0], 0, 12);
    peer_of("second", ends[1], 0, 12);
    peer_of("long", ends[0], 0, 100);
    peer_of("short", ends[0], 0, 6);
    peer_of("empty", ends[0], 0, 0);
    peer_of("negative", ends[0], 0, -1);
    number("write", six(CALL_SETSOCKOPT, (word)ends[0], 1, 17, (word) "\0\0\0\0", 4, 0));
    number("datagrams", call4(CALL_SOCKETPAIR, 1, 2, 0, (word)ends));
    peer_of("datagram", ends[0], 0, 12);
    peer_of("lone", call3(CALL_SOCKET, 1, 1, 0), 0, 12);
    peer_of("internet", call3(CALL_SOCKET, 2, 1, 0), 0, 12);
    sword server = call3(CALL_SOCKET, 1, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)where, sizeof where - 1));
    peer_of("bound", server, 0, 12);
    number("listen", call3(CALL_LISTEN, (word)server, 4, 0));
    peer_of("listening", server, 0, 12);
    sword parent = call3(CALL_GETPID, 0, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        sword client = call3(CALL_SOCKET, 1, 1, 0);
        number("connect", call3(CALL_CONNECT, (word)client, (word)where, sizeof where - 1));
        peer_of("client", client, parent, 12);
        peer_of("inherited", server, parent, 12);
        leave(0);
    }
    reap(child);
    sword accepted = call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    peer_of("accepted", accepted, child, 12);
}
