// 標準入力の一行ずつのシステムコールを呼び、答えと書かれた所を一行ずつ書く。
//
// 行は、空白で区切った番号と引数。引数は、数 (十進、負も)、`'名前` (0 で終わる文字列の番地)、`>長さ` (0xAA で埋めた、書かれる所の番地)、
// `<十六進` (その内容の、読み書きされる所の番地)、`^長さ` (その長さの先に触れられない番地が続く所の番地。内容は行をまたいで残る)、
// `[長さ:長さ,長さ:長さ` (二つの範囲の並びの番地。範囲は、触れられない番地までの長さと、範囲の長さ)。
// `{文字列,文字列` (文字列の番地と 0 の並びの番地。`#長さ` はその長さの文字列、`=` は一つ前と同じ番地、`*` は触れられない番地)。
// execve と execveat が成功すると、入れ替わったこのプログラムが、渡されたものと残っているものを答えの代わりに書き、次の行から続ける。
// `~` だけの行は、これまでに残ったどの時刻よりも壁時計が進むのを待ち、その時刻を書く。
// `@` だけの行は、記述子 3 以上を閉じ、umask を 022 にし、始めのディレクトリに新しいディレクトリを作って入る。
#include "linux.h"

enum { ROOM = 1 << 23, ANSWER = 1 << 16, BASE = 1000, WRITTEN = 1 << 14, WALL = 1 << 17, REST = BASE + 1, LONG = 1 << 22 };
// シグナルの扱い (sigaction) の、32 ビットの語の数。
enum { ACTION = 3 * sizeof(word) / 4 + 2 };

// 入れ替わるプログラムへ、記述子 REST のファイルで残すもの。後ろに標準入力の全てが続く。
struct rest {
    // 今の場面のディレクトリ。
    char name[8];
    // 次の行の位置と、標準入力の長さ。
    u32 at, len;
};

static struct rest rest = {"c000000", 0, 0};

static char *out;
static u32 used;
static u8 written[WRITTEN];

static void flush(void) {
    put(out, used);
    used = 0;
}

static void letter(char c) {
    if (used == ANSWER) flush();
    out[used++] = c;
}

static void decimal(sword value) {
    char digits[20];
    u32 n = 0;
    word left = value < 0 ? 0u - (word)value : (word)value;
    if (value < 0) letter('-');
    do digits[n++] = (char)('0' + left % 10); while (left /= 10);
    while (n) letter(digits[--n]);
}

static void check(sword result, int code) {
    if (result < 0) leave(code);
}

static u32 digit(char c) { return (u32)(c <= '9' ? c - '0' : c - 'a' + 10); }

static word amount(const char **at) {
    int negative = **at == '-';
    word value = 0;
    if (negative) ++*at;
    while (**at >= '0' && **at <= '9') value = value * 10 + (word)(*(*at)++ - '0');
    return negative ? 0u - value : value;
}

// `with` の番号と六つの引数で呼ぶ。
#ifdef __i386__
static sword invoke(const word *with) {
    sword result;
    __asm__ volatile("push %%ebp\n mov 24(%%edi), %%ebp\n mov (%%edi), %%eax\n mov 20(%%edi), %%edi\n int $0x80\n pop %%ebp"
                     : "=a"(result), "+D"(with) : "b"(with[1]), "c"(with[2]), "d"(with[3]), "S"(with[4]) : "memory", "cc");
    return result;
}
#else
static sword invoke(const word *with) { return call6(with[0], with[1], with[2], with[3], with[4], with[5], with[6]); }

// (64 ビットの時刻だけがある)
enum { SYS_clock_gettime64 = SYS_clock_gettime };
#endif

#ifdef __aarch64__
// i386 の古いシステムコールの、Arm64 での形。
enum { HERE = -100 };
static sword make(const char *name) { return call3(SYS_mkdirat, (word)HERE, (word)name, 0700); }
static sword opened(const char *name) { return call4(SYS_openat, (word)HERE, (word)name, 0, 0); }
static sword copy(word from, word to) { return call3(SYS_dup3, from, to, 0); }
static sword linked(const char *name, char *to, word len) { return call4(SYS_readlinkat, (word)HERE, (word)name, (word)to, len); }
#else
static sword make(const char *name) { return call3(SYS_mkdir, (word)name, 0700, 0); }
static sword opened(const char *name) { return call3(SYS_open, (word)name, 0, 0); }
static sword copy(word from, word to) { return call3(SYS_dup2, from, to, 0); }
static sword linked(const char *name, char *to, word len) { return call3(SYS_readlink, (word)name, (word)to, len); }
#endif

// 新しい場面。
static void fresh(void) {
    char *name = rest.name;
    for (int i = 6; ++name[i] > '9'; i--) name[i] = '0';
    check(call3(SYS_close_range, 3, BASE - 1, 0), 100);
    call3(SYS_umask, 022, 0, 0);
    check(call3(SYS_fchdir, BASE, 0, 0), 101);
    check(make(name), 102);
    check(call3(SYS_chdir, (word)name, 0, 0), 103);
}

static void word_of(const char *s) {
    while (*s) letter(*s++);
}

static void field(const char *name, sword value) {
    letter(' ');
    word_of(name);
    letter('=');
    decimal(value);
}

// 文字列の並び。長いものは長さと和だけ、見えない文字は番号で書く。
static void listed(const char *name, const char *const *texts) {
    letter(' ');
    word_of(name);
    letter('=');
    for (; *texts; texts++) {
        u32 len = (u32)length(*texts), sum = 0;
        letter('[');
        for (const u8 *c = (const u8 *)*texts; *c; c++) {
            sum = sum * 31 + *c;
            if (len > 300) continue;
            if (*c > ' ' && *c < 127) {
                letter((char)*c);
            } else {
                letter('\\');
                decimal(*c);
            }
        }
        if (len > 300) {
            decimal((int)len);
            letter(':');
            decimal((int)sum);
        }
        letter(']');
    }
}

// 入れ替わったこのプログラムに渡されたものと、残っているもの。機械ごとに違う番地と名前の前の方は書かない。
static void report(const word *stack) {
    decimal(0);
    field("argc", (int)stack[0]);
    listed("argv", (const char *const *)(stack + 1));
    const word *at = stack + 1 + stack[0] + 1;
    listed("env", (const char *const *)at);
    while (*at) at++;
    for (at++; at[0]; at += 2) {
        const char *const path[2] = {(const char *)at[1]};
        if (at[0] == 31) listed("execfn", path);
        if (at[0] == 23) field("secure", (int)at[1]);
    }
    static char link[4096], comm[16];
    const char *path[2] = {link};
    sword len = linked("/proc/self/exe", link, sizeof link - 1);
    check(len, 114);
    // (場面のディレクトリの中の名前か、最後の名前)
    for (sword i = 0, inside = 0; i < len; i++) {
        inside |= link[i] == '/' && link[i + 1] == 'c' && link[i + 2] == '0';
        if (link[i] == '/' && !inside) path[0] = link + i + 1;
        if (link[i] == '/' && inside) {
            path[0] = link + i;
            break;
        }
    }
    listed("exe", path);
    const char *const named[2] = {comm};
    check(call3(SYS_prctl, 16, (word)comm, 0), 115);
    listed("comm", named);
    static u32 set[8];
    check(call4(SYS_rt_sigprocmask, 0, 0, (word)set, 8), 116);
    field("mask", (int)set[0]);
    field("mask", (int)set[1]);
    for (u32 signal = 1; signal <= 64; signal++) {
        check(call4(SYS_rt_sigaction, signal, 0, (word)set, 8), 117);
        u32 any = 0;
        for (u32 i = 0; i < ACTION; i++) any |= set[i];
        if (!any) continue;
        field("signal", (int)signal);
        for (u32 i = 0; i < ACTION; i++) field("is", (int)set[i]);
    }
    check(call3(SYS_sigaltstack, 0, (word)set, 0), 118);
    static const u32 places[3] = {0, sizeof(word) / 4, sizeof(word) / 2};
    for (int i = 0; i < 3; i++) field("stack", (int)set[places[i]]);
    for (u32 fd = 0; fd < 1024; fd++) {
        sword closes = call3(SYS_fcntl, fd, 1, 0);
        if (closes < 0) continue;
        field("fd", (int)fd);
        field("closes", closes);
        if (fd > 2) field("at", call3(SYS_lseek, fd, 0, 1));
    }
    // (前のプログラムの届けが残っていれば断られる)
    static u8 section[32] __attribute__((aligned(32)));
    field("rseq", call4(SYS_rseq, (word)section, sizeof section, 0, 5));
#ifdef __i386__
    for (u32 entry = 12; entry < 15; entry++) {
        u32 desc[4] = {entry};
        field("area", call3(SYS_get_thread_area, (word)desc, 0, 0));
        field("base", (int)desc[1]);
        field("flags", (int)desc[3]);
    }
#endif
    letter('\n');
}

// 標準入力の全てと、次の行の位置を残す。
static void keep(const char *input, u32 at, u32 len) {
    if (call3(SYS_fcntl, REST, 1, 0) < 0) {
        sword fd = call4(SYS_openat, BASE, (word)".rest", 0102, 0600);
        check(fd, 119);
        check(call3(SYS_unlinkat, BASE, (word)".rest", 0), 120);
        check(copy((word)fd, REST), 121);
        check(call3(SYS_close, (word)fd, 0, 0), 122);
        for (u32 done = 0; done < len;) {
            sword wrote = call5(SYS_pwrite64, REST, (word)input + done, len - done, sizeof rest + done, 0);
            if (wrote <= 0) leave(123);
            done += (u32)wrote;
        }
    }
    rest.at = at;
    rest.len = len;
    if (call5(SYS_pwrite64, REST, (word)&rest, sizeof rest, 0, 0) != (sword)sizeof rest) leave(124);
}

// 入れ替わる前のプログラムの残した標準入力を読む。
static void resume(char *input) {
    if (call5(SYS_pread64, REST, (word)&rest, sizeof rest, 0, 0) != (sword)sizeof rest) leave(125);
    for (u32 done = rest.at; done < rest.len;) {
        sword got = call5(SYS_pread64, REST, (word)input + done, rest.len - done, sizeof rest + done, 0);
        if (got <= 0) leave(126);
        done += (u32)got;
    }
}

int start(word *stack) {
    // (記述子を読む前に、残ったものを見る)
    int resumed = call3(SYS_fcntl, REST, 1, 0) >= 0;
    // 読み手の無いパイプへの書き込みは、止まらずに EPIPE を答える (SIG_IGN = 1)。
    static const word ignore[5] = {1};
    if (!resumed) check(call4(SYS_rt_sigaction, 13, (word)ignore, 0, 8), 110);
    char *input = (char *)map(0, ROOM, 3, 0x22, (word)-1);
    out = (char *)map(0, ANSWER, 3, 0x22, (word)-1);
    // 長い文字列を作る所。
    char *strings = (char *)map(0, LONG, 3, 0x22, (word)-1);
    u32 len = 0;
    if (resumed) {
        report(stack);
        resume(input);
        len = rest.len;
    }
    for (sword got; !resumed && (got = call3(SYS_read, 0, (word)input + len, ROOM - 1 - len)); len += (u32)got) check(got, 104);
    // 触れられないページの手前まで続く場所。
    char *wall = (char *)map(0, WALL + 4096, 3, 0x22, (word)-1);
    for (u32 i = 0; i < WALL; i++) wall[i] = (char)(i * 7 + (i >> 8));
    wall += WALL;
    check(call3(SYS_munmap, (word)wall, 4096, 0), 111);
    if (!resumed) {
        sword base = opened(".");
        check(base, 105);
        check(copy((word)base, BASE), 106);
        check(call3(SYS_close, (word)base, 0, 0), 107);
    }
    char *at = input + rest.at;
    while (at < input + len) {
        char *line = at;
        while (*at != '\n') at++;
        *at++ = 0;
        if (*line == '@') {
            fresh();
            letter('@');
            letter('\n');
            continue;
        }
        if (*line == '~') {
            // (ファイルに残る時刻は、粗い時計より進んでいることがある。細かい時計の今を、粗い時計が超えるまで待つ)
            long long start[2], now[2];
            check(call3(SYS_clock_gettime64, 0, (word)start, 0), 112);
            static const sword pause[2] = {0, 100000};
            do {
                check(call3(SYS_nanosleep, (word)pause, 0, 0), 113);
                check(call3(SYS_clock_gettime64, 5, (word)now, 0), 112);
            } while (now[0] < start[0] || (now[0] == start[0] && now[1] <= start[1]));
            decimal((sword)now[0]);
            letter(' ');
            decimal((sword)now[1]);
            letter('\n');
            continue;
        }
        word with[7] = {0};
        u32 count = 0, room = 0, lists = 0;
        char *made = strings;
        const char *part = line;
        while (*part && count < 7) {
            if (*part == '\'') {
                with[count++] = (word)++part;
                while (*part && *part != ' ') part++;
                if (*part) *(char *)part++ = 0;
                continue;
            }
            if (*part == '>') {
                ++part;
                u32 size = (u32)amount(&part);
                if (size > WRITTEN - room) leave(108);
                for (u32 i = 0; i < size; i++) written[room + i] = 0xAA;
                with[count++] = (word)(written + room);
                room += size;
            } else if (*part == '<') {
                with[count++] = (word)(written + room);
                for (part++; *part && *part != ' '; part += 2) {
                    if (room == WRITTEN) leave(109);
                    written[room++] = (u8)(digit(part[0]) << 4 | digit(part[1]));
                }
            } else if (*part == '{') {
                static word pointers[2][64];
                word *to = pointers[lists++ & 1];
                u32 filled = 0;
                with[count++] = (word)to;
                ++part;
                int more = *part && *part != ' ';
                if (*part == ' ') part++;
                while (more) {
                    word pointer = (word)part;
                    if (*part == '*') {
                        pointer = 1;
                    } else if (*part == '=') {
                        pointer = filled ? to[filled - 1] : 0;
                    } else if (*part == '#') {
                        ++part;
                        word size = amount(&part);
                        if (made + size >= strings + LONG) leave(127);
                        pointer = (word)made;
                        for (word i = 0; i < size; i++) *made++ = 'x';
                        *made++ = 0;
                    }
                    if (filled == 63) leave(128);
                    to[filled++] = pointer;
                    while (*part && *part != ' ' && *part != ',') part++;
                    more = *part == ',';
                    if (*part) *(char *)part++ = 0;
                }
                to[filled] = 0;
                continue;
            } else if (*part == '^') {
                ++part;
                with[count++] = (word)wall - amount(&part);
            } else if (*part == '[') {
                static word ranges[4];
                for (int i = 0; i < 4; i++) {
                    ++part;
                    ranges[i] = i % 2 ? amount(&part) : (word)wall - amount(&part);
                }
                with[count++] = (word)ranges;
            } else {
                with[count++] = amount(&part);
            }
            if (*part == ' ') part++;
        }
        if (with[0] == SYS_execve || with[0] == SYS_execveat) {
            keep(input, (u32)(at - input), len);
            flush();
        }
        decimal(invoke(with));
        if (room) letter(' ');
        for (u32 i = 0; i < room; i++) {
            letter("0123456789abcdef"[written[i] >> 4]);
            letter("0123456789abcdef"[written[i] & 15]);
        }
        letter('\n');
    }
    flush();
    return 0;
}
