// `/proc/sys/kernel/random` の場面。process.c が proclimits.h の後で取り込む。

// `path` を先頭から `piece` バイトずつ読んで `into` に集め、集まった長さを返す。
static sword random_read(const char *path, char *into, word room, word piece) {
    sword fd = call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    if (fd < 0) return fd;
    sword length = 0, got = 0;
    do {
        got = call3(CALL_READ, (word)fd, (word)into + (word)length, piece < room - (word)length ? piece : room - (word)length);
        if (got > 0) length += got;
    } while (got > 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    return length;
}

static int lower_digit(char at) {
    return (at >= '0' && at <= '9') || (at >= 'a' && at <= 'f');
}

// 版 4 の UUID の一行の形をしているか。
static int identifier_line(const char *text, sword length) {
    if (length != 37 || text[36] != '\n') return 0;
    for (int at = 0; at < 36; at++) {
        int dash = at == 8 || at == 13 || at == 18 || at == 23;
        if (dash ? text[at] != '-' : !lower_digit(text[at])) return 0;
    }
    return text[14] == '4' && (text[19] == '8' || text[19] == '9' || text[19] == 'a' || text[19] == 'b');
}

static int same_line(const char *a, const char *b) {
    for (int at = 0; at < 37; at++)
        if (a[at] != b[at]) return 0;
    return 1;
}

static void random_settings(void) {
    static const char *const values[] = {
        "/proc/sys/kernel/random/entropy_avail", "/proc/sys/kernel/random/poolsize",
        "/proc/sys/kernel/random/urandom_min_reseed_secs", "/proc/sys/kernel/random/write_wakeup_threshold",
    };
    static char text[4][64];
    for (word at = 0; at < 4; at++) {
        sword length = random_read(values[at], text[0], sizeof text[0], sizeof text[0]);
        number("length", length);
        if (length > 0) put(text[0], (word)length);
        number("write", call4(CALL_OPENAT, (word)-100, (word)values[at], 1, 0));
    }
    const char *boot = "/proc/sys/kernel/random/boot_id", *fresh = "/proc/sys/kernel/random/uuid";
    number("boot", identifier_line(text[0], random_read(boot, text[0], 64, 64)));
    number("boot in pieces", identifier_line(text[1], random_read(boot, text[1], 64, 5)));
    number("boot stays", same_line(text[0], text[1]));
    sword child = fork_process();
    if (child == 0) {
        random_read(boot, text[1], 64, 64);
        number("child boot stays", same_line(text[0], text[1]));
        leave(0);
    }
    reap(child);
    number("fresh", identifier_line(text[2], random_read(fresh, text[2], 64, 64)));
    number("fresh again", identifier_line(text[3], random_read(fresh, text[3], 64, 64)));
    number("fresh changes", !same_line(text[2], text[3]));
    number("write boot", call4(CALL_OPENAT, (word)-100, (word)boot, 1, 0));
    number("write uuid", call4(CALL_OPENAT, (word)-100, (word)fresh, 1, 0));
}
