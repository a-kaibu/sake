// glibc が始めに使うシステムコールの答えを書く。機械や時刻で変わる値は、関係だけを書く。
#include "linux.h"

static u8 area[4096 * 3] __attribute__((aligned(4096)));

static void bytes(const char *name, const u8 *at, u32 len) {
    for (u32 i = 0; i < len; i += 4) hex(name, at[i] | at[i + 1] << 8 | at[i + 2] << 16 | (u32)at[i + 3] << 24);
}

static void randoms(void) {
    // 触れられない番地の手前まで埋まる。
    u8 *edge = area + 8192;
    hex("protect", (word)call3(SYS_mprotect, (word)edge, 4096, 0));
    for (u32 flags = 0; flags < 10; flags++) hex("random", (word)call3(SYS_getrandom, (word)area, 16, flags));
    hex("random-high", (word)call3(SYS_getrandom, (word)area, 16, 0x80000000));
    for (u32 len = 0; len < 70; len += 23) hex("random-len", (word)call3(SYS_getrandom, (word)area, len, 0));
    hex("random-large", (word)call3(SYS_getrandom, (word)area, 8192, 0));
    for (word room = 0; room < 5000; room += 1111) {
        word answer = (word)call3(SYS_getrandom, (word)(edge - room), 8192, 0);
#ifdef __aarch64__
        // Arm64 のカーネルは 16 バイトずつ写し、途中で止まった組を数えない。組の始まりはカーネルの作りで変わるので、一組に満たない差かを書く。
        if (room) answer = answer <= room && room - answer < 16;
#endif
        hex("random-edge", answer);
    }
    hex("random-none", (word)call3(SYS_getrandom, (word)edge, 0, 0));
    hex("random-nowhere", (word)call3(SYS_getrandom, 16, 4, 0));
    u32 used = 0;
    call3(SYS_getrandom, (word)area, 4096, 0);
    for (u32 i = 0; i < 4096; i++) used |= area[i];
    hex("random-used", used != 0);
}

static void limits(word process) {
    static u32 pair[4];
    u8 *edge = area + 8192;
    for (u32 resource = 0; resource < 20; resource++) {
        // コアと記述子の数は比べる側が決めるもの、待っているシグナル・プロセスの数と留めるメモリは機械ごとに違うもの。
        int fixed = resource != 4 && resource != 6 && resource != 7 && resource != 8 && resource != 11;
        for (u32 form = 0; form < 3; form++) {
            for (u32 i = 0; i < 4; i++) pair[i] = 0x55555555;
#ifndef __aarch64__
            if (form == 0) hex("limit", (word)call3(SYS_getrlimit, resource, (word)pair, 0));
            else
#endif
            hex("limit", form < 2 ? (word)call3(SYS_ugetrlimit, resource, (word)pair, 0)
                                   : (word)call4(SYS_prlimit64, 0, resource, 0, (word)pair));
            if (fixed) bytes("value", (u8 *)pair, 16);
        }
        hex("limit-nowhere", (word)call3(SYS_ugetrlimit, resource, 16, 0));
        hex("limit-edge", (word)call3(SYS_ugetrlimit, resource, (word)(edge - sizeof(word)), 0));
        hex("limit-new-nowhere", (word)call4(SYS_prlimit64, 0, resource, 16, 0));
        hex("limit-old-nowhere", (word)call4(SYS_prlimit64, 0, resource, 0, 16));
        hex("limit-own", (word)call4(SYS_prlimit64, process, resource, 0, 0));
        hex("limit-nobody", (word)call4(SYS_prlimit64, 0x7fffffff, resource, 0, 0));
        hex("limit-negative", (word)call4(SYS_prlimit64, 0xffffffff, resource, 0, 0));
    }
}

// capget・capset: 版と番号の誤り、特権の無いスレッドの空の集まりと、それを広げる頼み。
static void capabilities(void) {
    static u32 header[2], data[7];
    static const u32 versions[] = {0x19980330, 0x20071026, 0x20080522, 0x12345678};
    u32 own = (u32)call3(SYS_getpid, 0, 0, 0);
    for (u32 v = 0; v < 4; v++) {
        header[0] = versions[v], header[1] = 0;
        hex("cap-probe", (word)call3(SYS_capget, (word)header, 0, 0));
        hex("cap-version", header[0]);
        header[0] = versions[v];
        for (u32 i = 0; i < 7; i++) data[i] = 0x55555555;
        hex("cap-get", (word)call3(SYS_capget, (word)header, (word)data, 0));
        hex("cap-left", header[0]);
        for (u32 i = 0; i < 7; i++) hex("cap-word", data[i]);
    }
    static const u32 others[] = {0xffffffff, 0x7ffffff0};
    for (u32 i = 0; i < 2; i++) {
        header[0] = 0x20080522, header[1] = others[i];
        hex("cap-pid", (word)call3(SYS_capget, (word)header, (word)data, 0));
        hex("cap-set-pid", (word)call3(SYS_capset, (word)header, (word)data, 0));
    }
    header[1] = own;
    hex("cap-own", (word)call3(SYS_capget, (word)header, (word)data, 0));
    hex("cap-nowhere", (word)call3(SYS_capget, 16, (word)data, 0));
    hex("cap-data-nowhere", (word)call3(SYS_capget, (word)header, 16, 0));
    hex("cap-set-nowhere", (word)call3(SYS_capset, (word)header, 16, 0));
    for (u32 i = 0; i < 7; i++) data[i] = 0;
    hex("cap-set-none", (word)call3(SYS_capset, (word)header, (word)data, 0));
    for (u32 i = 0; i < 6; i++) {
        data[i] = 1;
        hex("cap-set-one", (word)call3(SYS_capset, (word)header, (word)data, 0));
        data[i] = 0;
    }
    // 知らない番号の権限は落とす。
    data[4] = 0x80000000;
    hex("cap-set-unknown", (word)call3(SYS_capset, (word)header, (word)data, 0));
    header[0] = 0x12345678;
    hex("cap-set-version", (word)call3(SYS_capset, (word)header, (word)data, 0));
    hex("cap-version", header[0]);
}

static void names(void) {
    static u8 name[20];
    u8 *edge = area + 8192;
    hex("name", (word)call3(SYS_prctl, 16, (word)name, 0));
    bytes("own", name, 20);
    const char *given[] = {"", "short", "exactly-fifteen", "much-longer-than-sixteen"};
    for (u32 i = 0; i < 4; i++) {
        hex("rename", (word)call3(SYS_prctl, 15, (word)given[i], 0));
        hex("name", (word)call3(SYS_prctl, 16, (word)name, 0));
        bytes("now", name, 20);
    }
    // 触れられない番地の手前に、終わりのある文字列と無い文字列。
    edge[-3] = 'a', edge[-2] = 'b', edge[-1] = 0;
    hex("rename-edge", (word)call3(SYS_prctl, 15, (word)(edge - 3), 0));
    edge[-1] = 'c';
    hex("rename-over", (word)call3(SYS_prctl, 15, (word)(edge - 3), 0));
    for (u32 i = 1; i < 16; i++) edge[-(int)i] = 'd';
    hex("rename-fit", (word)call3(SYS_prctl, 15, (word)(edge - 15), 0));
    hex("rename-nowhere", (word)call3(SYS_prctl, 15, 16, 0));
    hex("name-nowhere", (word)call3(SYS_prctl, 16, 16, 0));
    hex("name", (word)call3(SYS_prctl, 16, (word)name, 0));
    // PR_CAPBSET_READ: CAP_CHOWN はあり、41 番から先は無い。
    hex("capability", (word)call3(SYS_prctl, 23, 0, 0));
    hex("capability-past", (word)call3(SYS_prctl, 23, 41, 0));
    hex("capability-far", (word)call3(SYS_prctl, 23, 64, 0));
    // PR_SET_THP_DISABLE・PR_GET_THP_DISABLE: 使わない欄が 0 でなければ断り、立てた旗は写した子が継ぐ。
    hex("huge", (word)call5(SYS_prctl, 42, 0, 0, 0, 0));
    for (u32 i = 0; i < 4; i++)
        hex("huge-get-extra", (word)call5(SYS_prctl, 42, i == 0, i == 1, i == 2, i == 3));
    for (u32 i = 0; i < 3; i++)
        hex("huge-set-extra", (word)call5(SYS_prctl, 41, 1, i == 0, i == 1, i == 2));
    hex("huge-clear-extra", (word)call5(SYS_prctl, 41, 0, 1, 0, 0));
    hex("huge", (word)call5(SYS_prctl, 42, 0, 0, 0, 0));
    hex("huge-disable", (word)call5(SYS_prctl, 41, 7, 0, 0, 0));
    hex("huge", (word)call5(SYS_prctl, 42, 0, 0, 0, 0));
    static int status;
    sword child = call5(SYS_clone, 17, 0, 0, 0, 0);
    if (child == 0) call3(SYS_exit_group, (word)call5(SYS_prctl, 42, 0, 0, 0, 0), 0, 0);
    call4(SYS_wait4, (word)child, (word)&status, 0, 0);
    hex("huge-child", (word)status);
    hex("huge-enable", (word)call5(SYS_prctl, 41, 0, 0, 0, 0));
    hex("huge", (word)call5(SYS_prctl, 42, 0, 0, 0, 0));
    bytes("last", name, 20);
    // setfsuid・setfsgid: 答えは替える前の番号で、特権が無ければ今の番号の他へは替わらない。
    for (u32 i = 0; i < 2; i++) {
        word number = i ? SYS_setfsgid32 : SYS_setfsuid32, own = (word)call3(i ? SYS_getgid32 : SYS_getuid32, 0, 0, 0);
        hex("file-own", (word)call3(number, own, 0, 0) == own);
        hex("file-none", (word)call3(number, (word)-1, 0, 0) == own);
        hex("file-other", (word)call3(number, own + 1, 0, 0) == own);
        hex("file-after", (word)call3(number, (word)-1, 0, 0) == own);
    }
    capabilities();
    // ログインの番号と端末の装置の並び: 開ける向き。
    static const char *const told[] = {"/proc/self/loginuid", "/proc/tty/drivers"};
    for (u32 i = 0; i < 2; i++)
        for (u32 mode = 0; mode < 2; mode++) {
            sword fd = call3(SYS_openat, (word)-100, (word)told[i], mode);
            hex("told-open", fd < 0 ? (word)fd : 1);
            if (fd >= 0) call3(SYS_close, (word)fd, 0, 0);
        }
}

static void restartable(void) {
    static u32 own[16] __attribute__((aligned(64))), other[16] __attribute__((aligned(64)));
    word at = (word)own;
    hex("undo-none", (word)call4(SYS_rseq, at, 32, 1, 5));
    hex("undo-zero", (word)call4(SYS_rseq, 0, 0, 1, 0));
    // (どの版にも無い旗。2 は 6.19 から意味を持つ)
    hex("flags", (word)call4(SYS_rseq, at, 32, 0x40000000, 5));
    hex("short", (word)call4(SYS_rseq, at, 28, 0, 5));
    hex("crooked", (word)call4(SYS_rseq, at + 16, 32, 0, 5));
    own[1] = own[5] = own[6] = 0x77777777;
    hex("register", (word)call4(SYS_rseq, at, 32, 0, 5));
    hex("numbered", own[0] == own[1] && own[1] < 4096 && own[5] < 4096 && own[6] < 4096);
    hex("again", (word)call4(SYS_rseq, at, 32, 0, 5));
    hex("again-sign", (word)call4(SYS_rseq, at, 32, 0, 6));
    hex("again-other", (word)call4(SYS_rseq, (word)other, 32, 0, 5));
    hex("again-long", (word)call4(SYS_rseq, at, 64, 0, 5));
    hex("undo-flags", (word)call4(SYS_rseq, at, 32, 3, 5));
    hex("undo-sign", (word)call4(SYS_rseq, at, 32, 1, 6));
    hex("undo-other", (word)call4(SYS_rseq, (word)other, 32, 1, 5));
    hex("undo-long", (word)call4(SYS_rseq, at, 64, 1, 5));
    hex("undo", (word)call4(SYS_rseq, at, 32, 1, 5));
    for (u32 i = 0; i < 7; i++) hex("undone", own[i]);
    hex("undo-again", (word)call4(SYS_rseq, at, 32, 1, 5));
    hex("register", (word)call4(SYS_rseq, at, 32, 0, 9));
    hex("undo", (word)call4(SYS_rseq, at, 32, 1, 9));
}

// 番号 `clock` の時計を読み、始まりからのナノ秒を `at` へ書く。時刻の形でなければ最大の値を書く。
static sword clock_at(word number, word clock, u64 *at) {
    static u64 wide[2];
    static word narrow[2];
    int longs = number == SYS_clock_gettime;
    sword answer = call3(number, clock, longs ? (word)narrow : (word)wide, 0);
    u64 seconds = longs ? narrow[0] : wide[0], nanos = longs ? narrow[1] : wide[1];
    *at = answer || nanos >= 1000000000 ? ~0ull : seconds * 1000000000 + nanos;
    return answer;
}

// 時計の刻み。粗い時計の刻みはカーネルの設定で変わるので、値は比べない。
static void resolution(word number, u32 clock) {
    static u64 told[2];
    sword answer = call3(number, clock, (word)told, 0);
    hex("getres", (word)answer);
    if (!answer && clock != 5 && clock != 6) {
        // 時刻の欄は、`long` の形なら語の幅、64 ビットの形なら 8 バイト。
        int longs = number == SYS_clock_getres && sizeof(word) == 4;
        u32 *narrow = (u32 *)told;
        hex("res-seconds", (word)(longs ? narrow[0] : told[0]));
        hex("res-nanos", (word)(longs ? narrow[1] : told[1]));
    }
    hex("getres-nowhere", (word)call3(number, clock, 16, 0));
    hex("getres-unread", (word)call3(number, clock, 0, 0));
}

static void clocks(void) {
#ifndef __i386__
    const word wide = SYS_clock_gettime;
    const word wide_resolution = SYS_clock_getres;
#else
    const word wide = SYS_clock_gettime64;
    const word wide_resolution = SYS_clock_getres_time64;
#endif
    for (u32 round = 0; round < 20; round++) {
        // (16 から 23 は 6.17 から補助の時計。どの版にも無い番号を使う)
        u32 clock = round < 16 ? round : round + 100;
        // 使った CPU の時間と、電池で動く時計のある機械だけにあるもの。
        if (clock == 2 || clock == 3 || clock == 8 || clock == 9) continue;
        u64 first, second;
        hex("clock", (word)clock_at(SYS_clock_gettime, clock, &first));
        sword again = clock_at(wide, clock, &second);
        hex("clock64", (word)again);
        if (!again) hex("order", second != ~0ull && first <= second);
        hex("clock-nowhere", (word)call3(SYS_clock_gettime, clock, 16, 0));
        hex("clock64-edge", (word)call3(wide, clock, (word)(area + 8192 - 8), 0));
        resolution(SYS_clock_getres, clock);
        resolution(wide_resolution, clock);
    }
    u64 now;
    clock_at(SYS_clock_gettime, 0, &now);
    word told = (word)(now / 1000000000);
#ifndef __aarch64__
    static word seconds;
    word before = (word)call3(SYS_time, 0, 0, 0);
    told = (word)call3(SYS_time, (word)&seconds, 0, 0);
    hex("time", told == seconds && before <= told && before > 1600000000);
    hex("time-nowhere", (word)call3(SYS_time, 16, 0, 0));
#endif
    static word day[2];
    static u32 zone[2] = {5, 5};
    hex("day", (word)call3(SYS_gettimeofday, (word)day, (word)zone, 0));
    hex("day-order", day[0] >= told && day[1] < 1000000);
    hex("zone", zone[0] | zone[1]);
    hex("day-none", (word)call3(SYS_gettimeofday, 0, 0, 0));
    hex("day-nowhere", (word)call3(SYS_gettimeofday, 16, 0, 0));
    hex("zone-nowhere", (word)call3(SYS_gettimeofday, 0, 16, 0));
}

static void files(void) {
    static u32 offset[2];
    static const u32 fds[] = {0, 1, 2, 77, 0xffffffff};
    for (u32 to = 0; to < 5; to++) {
        for (u32 from = 0; from < 5; from++) {
            for (u32 form = 0; form < 2; form++) {
#ifdef __aarch64__
                u32 number = SYS_sendfile64;
#else
                u32 number = form ? SYS_sendfile64 : SYS_sendfile;
#endif
                hex("send", (word)call4(number, fds[to], fds[from], 0, 16));
                hex("send-at", (word)call4(number, fds[to], fds[from], (word)offset, 16));
                hex("send-nowhere", (word)call4(number, fds[to], fds[from], 16, 16));
            }
        }
    }
}

#ifdef __i386__
enum { SET_USER = SYS_setuid, SET_GROUP = SYS_setgid };
#else
enum { SET_USER = SYS_setuid32, SET_GROUP = SYS_setgid32 };
#endif

// 特権があれば替わり、無ければ断られる。
static void identities(void) {
    u32 user = (word)call3(SYS_getuid32, 0, 0, 0), group = (word)call3(SYS_getgid32, 0, 0, 0);
    const u32 wanted[] = {0xffffffff, group, 4321, 1234, group, 0};
    for (u32 round = 0; round < 2; round++) {
        for (u32 i = 0; i < 6; i++) {
            hex("group", (word)call3(i & 1 ? SYS_setgid32 : SET_GROUP, wanted[i], 0, 0));
            hex("is", (word)call3(SYS_getegid32, 0, 0, 0));
        }
        const u32 users[] = {0xffffffff, user, 1234, user, 0, 1234 | 0x50000};
        for (u32 i = 0; i < 6; i++) {
            hex("user", (word)call3(i & 1 ? SET_USER : SYS_setuid32, users[i], 0, 0));
            hex("is", (word)call3(SYS_geteuid32, 0, 0, 0));
        }
    }
}

// 実・実効・保存の識別を、三つの番地へ順に書く。書けない番地の手前は書けている。
static void triples(void) {
    static u32 ids[3];
    // i386 には 16 ビットの番号 (165・171) もあり、下の半分だけを書く。
#ifndef __i386__
    const word calls[] = {SYS_getresuid32, SYS_getresgid32};
#else
    const word calls[] = {SYS_getresuid32, SYS_getresgid32, 165, 171};
#endif
    for (u32 call = 0; call < sizeof calls / sizeof *calls; call++) {
        for (u32 broken = 0; broken < 4; broken++) {
            u32 *at[3] = {&ids[0], &ids[1], &ids[2]};
            if (broken < 3) at[broken] = (u32 *)16;
            for (u32 i = 0; i < 3; i++) ids[i] = 0xffffffff;
            hex("triple", (word)call3(calls[call], (word)at[0], (word)at[1], (word)at[2]));
            for (u32 i = 0; i < 3; i++) hex("id", ids[i]);
        }
    }
}

// 書けない並びを届けると、断らずに終わらせる (6.19 からは EFAULT)。
static void unwritable(void) {
    static u8 fixed[4096] __attribute__((aligned(4096)));
    hex("protect", (word)call3(SYS_mprotect, (word)fixed, 4096, 1));
    call4(SYS_rseq, (word)fixed, 32, 0, 5);
    text("alive\n");
}

// 引数があれば、書けない並びだけを届ける。
int start(word *stack) {
    if (stack[0] > 1) {
        unwritable();
        return 0;
    }
    word process = (word)call3(SYS_getpid, 0, 0, 0);
    randoms();
    limits(process);
    names();
    restartable();
    clocks();
    files();
    identities();
    triples();
    return 0;
}
