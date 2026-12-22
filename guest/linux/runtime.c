// glibc が始めに使うシステムコールの答えを書く。機械や時刻で変わる値は、関係だけを書く。
#include "linux.h"

typedef unsigned long long u64;

static u8 area[4096 * 3] __attribute__((aligned(4096)));

static void bytes(const char *name, const u8 *at, u32 len) {
    for (u32 i = 0; i < len; i += 4) hex(name, at[i] | at[i + 1] << 8 | at[i + 2] << 16 | (u32)at[i + 3] << 24);
}

static void randoms(void) {
    // 触れられない番地の手前まで埋まる。
    u8 *edge = area + 8192;
    hex("protect", (u32)call3(SYS_mprotect, (u32)edge, 4096, 0));
    for (u32 flags = 0; flags < 10; flags++) hex("random", (u32)call3(SYS_getrandom, (u32)area, 16, flags));
    hex("random-high", (u32)call3(SYS_getrandom, (u32)area, 16, 0x80000000));
    for (u32 len = 0; len < 70; len += 23) hex("random-len", (u32)call3(SYS_getrandom, (u32)area, len, 0));
    hex("random-large", (u32)call3(SYS_getrandom, (u32)area, 8192, 0));
    for (u32 room = 0; room < 5000; room += 1111) hex("random-edge", (u32)call3(SYS_getrandom, (u32)(edge - room), 8192, 0));
    hex("random-none", (u32)call3(SYS_getrandom, (u32)edge, 0, 0));
    hex("random-nowhere", (u32)call3(SYS_getrandom, 16, 4, 0));
    u32 used = 0;
    call3(SYS_getrandom, (u32)area, 4096, 0);
    for (u32 i = 0; i < 4096; i++) used |= area[i];
    hex("random-used", used != 0);
}

static void limits(u32 process) {
    static u32 pair[4];
    u8 *edge = area + 8192;
    for (u32 resource = 0; resource < 20; resource++) {
        // コアと記述子の数は比べる側が決めるもの、待っているシグナル・プロセスの数と留めるメモリは機械ごとに違うもの。
        int fixed = resource != 4 && resource != 6 && resource != 7 && resource != 8 && resource != 11;
        for (u32 form = 0; form < 3; form++) {
            for (u32 i = 0; i < 4; i++) pair[i] = 0x55555555;
            hex("limit", form == 0 ? (u32)call3(SYS_getrlimit, resource, (u32)pair, 0)
                       : form == 1 ? (u32)call3(SYS_ugetrlimit, resource, (u32)pair, 0)
                                   : (u32)call4(SYS_prlimit64, 0, resource, 0, (u32)pair));
            if (fixed) bytes("value", (u8 *)pair, 16);
        }
        hex("limit-nowhere", (u32)call3(SYS_getrlimit, resource, 16, 0));
        hex("limit-edge", (u32)call3(SYS_ugetrlimit, resource, (u32)(edge - 4), 0));
        hex("limit-new-nowhere", (u32)call4(SYS_prlimit64, 0, resource, 16, 0));
        hex("limit-old-nowhere", (u32)call4(SYS_prlimit64, 0, resource, 0, 16));
        hex("limit-own", (u32)call4(SYS_prlimit64, process, resource, 0, 0));
        hex("limit-nobody", (u32)call4(SYS_prlimit64, 0x7fffffff, resource, 0, 0));
        hex("limit-negative", (u32)call4(SYS_prlimit64, 0xffffffff, resource, 0, 0));
    }
}

static void names(void) {
    static u8 name[20];
    u8 *edge = area + 8192;
    hex("name", (u32)call3(SYS_prctl, 16, (u32)name, 0));
    bytes("own", name, 20);
    const char *given[] = {"", "short", "exactly-fifteen", "much-longer-than-sixteen"};
    for (u32 i = 0; i < 4; i++) {
        hex("rename", (u32)call3(SYS_prctl, 15, (u32)given[i], 0));
        hex("name", (u32)call3(SYS_prctl, 16, (u32)name, 0));
        bytes("now", name, 20);
    }
    // 触れられない番地の手前に、終わりのある文字列と無い文字列。
    edge[-3] = 'a', edge[-2] = 'b', edge[-1] = 0;
    hex("rename-edge", (u32)call3(SYS_prctl, 15, (u32)(edge - 3), 0));
    edge[-1] = 'c';
    hex("rename-over", (u32)call3(SYS_prctl, 15, (u32)(edge - 3), 0));
    for (u32 i = 1; i < 16; i++) edge[-(int)i] = 'd';
    hex("rename-fit", (u32)call3(SYS_prctl, 15, (u32)(edge - 15), 0));
    hex("rename-nowhere", (u32)call3(SYS_prctl, 15, 16, 0));
    hex("name-nowhere", (u32)call3(SYS_prctl, 16, 16, 0));
    hex("name", (u32)call3(SYS_prctl, 16, (u32)name, 0));
    bytes("last", name, 20);
}

static void restartable(void) {
    static u32 own[16] __attribute__((aligned(64))), other[16] __attribute__((aligned(64)));
    u32 at = (u32)own;
    hex("undo-none", (u32)call4(SYS_rseq, at, 32, 1, 5));
    hex("undo-zero", (u32)call4(SYS_rseq, 0, 0, 1, 0));
    // (どの版にも無い旗。2 は 6.19 から意味を持つ)
    hex("flags", (u32)call4(SYS_rseq, at, 32, 0x40000000, 5));
    hex("short", (u32)call4(SYS_rseq, at, 28, 0, 5));
    hex("crooked", (u32)call4(SYS_rseq, at + 16, 32, 0, 5));
    own[1] = own[5] = own[6] = 0x77777777;
    hex("register", (u32)call4(SYS_rseq, at, 32, 0, 5));
    hex("numbered", own[0] == own[1] && own[1] < 4096 && own[5] < 4096 && own[6] < 4096);
    hex("again", (u32)call4(SYS_rseq, at, 32, 0, 5));
    hex("again-sign", (u32)call4(SYS_rseq, at, 32, 0, 6));
    hex("again-other", (u32)call4(SYS_rseq, (u32)other, 32, 0, 5));
    hex("again-long", (u32)call4(SYS_rseq, at, 64, 0, 5));
    hex("undo-flags", (u32)call4(SYS_rseq, at, 32, 3, 5));
    hex("undo-sign", (u32)call4(SYS_rseq, at, 32, 1, 6));
    hex("undo-other", (u32)call4(SYS_rseq, (u32)other, 32, 1, 5));
    hex("undo-long", (u32)call4(SYS_rseq, at, 64, 1, 5));
    hex("undo", (u32)call4(SYS_rseq, at, 32, 1, 5));
    for (u32 i = 0; i < 7; i++) hex("undone", own[i]);
    hex("undo-again", (u32)call4(SYS_rseq, at, 32, 1, 5));
    hex("register", (u32)call4(SYS_rseq, at, 32, 0, 9));
    hex("undo", (u32)call4(SYS_rseq, at, 32, 1, 9));
}

static void clocks(void) {
    static u32 before[4], after[4];
    for (u32 round = 0; round < 20; round++) {
        // (16 から 23 は 6.17 から補助の時計。どの版にも無い番号を使う)
        u32 clock = round < 16 ? round : round + 100;
        // 使った CPU の時間と、電池で動く時計のある機械だけにあるもの。
        if (clock == 2 || clock == 3 || clock == 8 || clock == 9) continue;
        hex("clock", (u32)call3(SYS_clock_gettime, clock, (u32)before, 0));
        int again = call3(SYS_clock_gettime64, clock, (u32)after, 0);
        hex("clock64", (u32)again);
        if (!again) {
            u64 first = (u64)before[0] * 1000000000 + before[1], second = (u64)after[0] * 1000000000 + after[2];
            hex("order", first <= second && !after[1] && !after[3] && after[2] < 1000000000);
        }
        hex("clock-nowhere", (u32)call3(SYS_clock_gettime, clock, 16, 0));
        hex("clock64-edge", (u32)call3(SYS_clock_gettime64, clock, (u32)(area + 8192 - 8), 0));
    }
    u32 seconds;
    u32 now = (u32)call3(SYS_time, 0, 0, 0);
    u32 told = (u32)call3(SYS_time, (u32)&seconds, 0, 0);
    hex("time", told == seconds && now <= told && now > 1600000000);
    hex("time-nowhere", (u32)call3(SYS_time, 16, 0, 0));
    static u32 day[2], zone[2] = {5, 5};
    hex("day", (u32)call3(SYS_gettimeofday, (u32)day, (u32)zone, 0));
    hex("day-order", day[0] >= told && day[1] < 1000000);
    hex("zone", zone[0] | zone[1]);
    hex("day-none", (u32)call3(SYS_gettimeofday, 0, 0, 0));
    hex("day-nowhere", (u32)call3(SYS_gettimeofday, 16, 0, 0));
    hex("zone-nowhere", (u32)call3(SYS_gettimeofday, 0, 16, 0));
}

static void files(void) {
    static u32 offset[2];
    static const u32 fds[] = {0, 1, 2, 77, 0xffffffff};
    for (u32 to = 0; to < 5; to++) {
        for (u32 from = 0; from < 5; from++) {
            for (u32 form = 0; form < 2; form++) {
                u32 number = form ? SYS_sendfile64 : SYS_sendfile;
                hex("send", (u32)call4(number, fds[to], fds[from], 0, 16));
                hex("send-at", (u32)call4(number, fds[to], fds[from], (u32)offset, 16));
                hex("send-nowhere", (u32)call4(number, fds[to], fds[from], 16, 16));
            }
        }
    }
}

// 特権があれば替わり、無ければ断られる。
static void identities(void) {
    u32 user = (u32)call3(SYS_getuid32, 0, 0, 0), group = (u32)call3(SYS_getgid32, 0, 0, 0);
    const u32 wanted[] = {0xffffffff, group, 4321, 1234, group, 0};
    for (u32 round = 0; round < 2; round++) {
        for (u32 i = 0; i < 6; i++) {
            hex("group", (u32)call3(i & 1 ? SYS_setgid32 : SYS_setgid, wanted[i], 0, 0));
            hex("is", (u32)call3(SYS_getegid32, 0, 0, 0));
        }
        const u32 users[] = {0xffffffff, user, 1234, user, 0, 1234 | 0x50000};
        for (u32 i = 0; i < 6; i++) {
            hex("user", (u32)call3(i & 1 ? SYS_setuid : SYS_setuid32, users[i], 0, 0));
            hex("is", (u32)call3(SYS_geteuid32, 0, 0, 0));
        }
    }
}

// 書けない並びを届けると、断らずに終わらせる (6.19 からは EFAULT)。
static void unwritable(void) {
    static u8 fixed[4096] __attribute__((aligned(4096)));
    hex("protect", (u32)call3(SYS_mprotect, (u32)fixed, 4096, 1));
    call4(SYS_rseq, (u32)fixed, 32, 0, 5);
    text("alive\n");
}

// 引数があれば、書けない並びだけを届ける。
int start(u32 *stack) {
    if (stack[0] > 1) {
        unwritable();
        return 0;
    }
    u32 process = (u32)call3(SYS_getpid, 0, 0, 0);
    randoms();
    limits(process);
    names();
    restartable();
    clocks();
    files();
    identities();
    return 0;
}
