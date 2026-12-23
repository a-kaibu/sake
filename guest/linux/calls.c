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

static void decimal(int value) {
    char digits[10];
    u32 n = 0, left = value < 0 ? 0u - (u32)value : (u32)value;
    if (value < 0) letter('-');
    do digits[n++] = (char)('0' + left % 10); while (left /= 10);
    while (n) letter(digits[--n]);
}

static void check(int result, int code) {
    if (result < 0) leave(code);
}

static u32 digit(char c) { return (u32)(c <= '9' ? c - '0' : c - 'a' + 10); }

static u32 amount(const char **at) {
    int negative = **at == '-';
    u32 value = 0;
    if (negative) ++*at;
    while (**at >= '0' && **at <= '9') value = value * 10 + (u32)(*(*at)++ - '0');
    return negative ? 0u - value : value;
}

// `with` の番号と六つの引数で呼ぶ。
static int call6(const u32 *with) {
    int result;
    __asm__ volatile("push %%ebp\n mov 24(%%edi), %%ebp\n mov (%%edi), %%eax\n mov 20(%%edi), %%edi\n int $0x80\n pop %%ebp"
                     : "=a"(result), "+D"(with) : "b"(with[1]), "c"(with[2]), "d"(with[3]), "S"(with[4]) : "memory", "cc");
    return result;
}

// 新しい場面。
static void fresh(void) {
    char *name = rest.name;
    for (int i = 6; ++name[i] > '9'; i--) name[i] = '0';
    check(call3(SYS_close_range, 3, BASE - 1, 0), 100);
    call3(SYS_umask, 022, 0, 0);
    check(call3(SYS_fchdir, BASE, 0, 0), 101);
    check(call3(SYS_mkdir, (u32)name, 0700, 0), 102);
    check(call3(SYS_chdir, (u32)name, 0, 0), 103);
}

static void word_of(const char *s) {
    while (*s) letter(*s++);
}

static void field(const char *name, int value) {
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
        u32 len = length(*texts), sum = 0;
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
    int len = call3(SYS_readlink, (u32)"/proc/self/exe", (u32)link, sizeof link - 1);
    check(len, 114);
    // (場面のディレクトリの中の名前か、最後の名前)
    for (int i = 0, inside = 0; i < len; i++) {
        inside |= link[i] == '/' && link[i + 1] == 'c' && link[i + 2] == '0';
        if (link[i] == '/' && !inside) path[0] = link + i + 1;
        if (link[i] == '/' && inside) {
            path[0] = link + i;
            break;
        }
    }
    listed("exe", path);
    const char *const named[2] = {comm};
    check(call3(SYS_prctl, 16, (u32)comm, 0), 115);
    listed("comm", named);
    u32 set[5];
    check(call4(SYS_rt_sigprocmask, 0, 0, (u32)set, 8), 116);
    field("mask", (int)set[0]);
    field("mask", (int)set[1]);
    for (u32 signal = 1; signal <= 64; signal++) {
        check(call4(SYS_rt_sigaction, signal, 0, (u32)set, 8), 117);
        if (!(set[0] | set[1] | set[2] | set[3] | set[4])) continue;
        field("signal", (int)signal);
        for (int i = 0; i < 5; i++) field("is", (int)set[i]);
    }
    check(call3(SYS_sigaltstack, 0, (u32)set, 0), 118);
    for (int i = 0; i < 3; i++) field("stack", (int)set[i]);
    for (u32 fd = 0; fd < 1024; fd++) {
        int closes = call3(SYS_fcntl, fd, 1, 0);
        if (closes < 0) continue;
        field("fd", (int)fd);
        field("closes", closes);
        if (fd > 2) field("at", call3(SYS_lseek, fd, 0, 1));
    }
    // (前のプログラムの届けが残っていれば断られる)
    static u8 section[32] __attribute__((aligned(32)));
    field("rseq", call4(SYS_rseq, (u32)section, sizeof section, 0, 5));
    for (u32 entry = 12; entry < 15; entry++) {
        u32 desc[4] = {entry};
        field("area", call3(SYS_get_thread_area, (u32)desc, 0, 0));
        field("base", (int)desc[1]);
        field("flags", (int)desc[3]);
    }
    letter('\n');
}

// 標準入力の全てと、次の行の位置を残す。
static void keep(const char *input, u32 at, u32 len) {
    if (call3(SYS_fcntl, REST, 1, 0) < 0) {
        int fd = call4(SYS_openat, BASE, (u32)".rest", 0102, 0600);
        check(fd, 119);
        check(call3(SYS_unlinkat, BASE, (u32)".rest", 0), 120);
        check(call3(SYS_dup2, (u32)fd, REST, 0), 121);
        check(call3(SYS_close, (u32)fd, 0, 0), 122);
        for (u32 done = 0; done < len;) {
            int wrote = call5(SYS_pwrite64, REST, (u32)input + done, len - done, sizeof rest + done, 0);
            if (wrote <= 0) leave(123);
            done += (u32)wrote;
        }
    }
    rest.at = at;
    rest.len = len;
    if (call5(SYS_pwrite64, REST, (u32)&rest, sizeof rest, 0, 0) != sizeof rest) leave(124);
}

// 入れ替わる前のプログラムの残した標準入力を読む。
static void resume(char *input) {
    if (call5(SYS_pread64, REST, (u32)&rest, sizeof rest, 0, 0) != sizeof rest) leave(125);
    for (u32 done = rest.at; done < rest.len;) {
        int got = call5(SYS_pread64, REST, (u32)input + done, rest.len - done, sizeof rest + done, 0);
        if (got <= 0) leave(126);
        done += (u32)got;
    }
}

int start(word *stack) {
    // (記述子を読む前に、残ったものを見る)
    int resumed = call3(SYS_fcntl, REST, 1, 0) >= 0;
    // 読み手の無いパイプへの書き込みは、止まらずに EPIPE を答える (SIG_IGN = 1)。
    static const u32 ignore[5] = {1};
    if (!resumed) check(call4(SYS_rt_sigaction, 13, (u32)ignore, 0, 8), 110);
    char *input = (char *)call5(SYS_mmap2, 0, ROOM, 3, 0x22, (u32)-1);
    out = (char *)call5(SYS_mmap2, 0, ANSWER, 3, 0x22, (u32)-1);
    // 長い文字列を作る所。
    char *strings = (char *)call5(SYS_mmap2, 0, LONG, 3, 0x22, (u32)-1);
    u32 len = 0;
    if (resumed) {
        report(stack);
        resume(input);
        len = rest.len;
    }
    for (int got; !resumed && (got = call3(SYS_read, 0, (u32)input + len, ROOM - 1 - len)); len += (u32)got) check(got, 104);
    // 触れられないページの手前まで続く場所。
    char *wall = (char *)call5(SYS_mmap2, 0, WALL + 4096, 3, 0x22, (u32)-1);
    for (u32 i = 0; i < WALL; i++) wall[i] = (char)(i * 7 + (i >> 8));
    wall += WALL;
    check(call3(SYS_munmap, (u32)wall, 4096, 0), 111);
    if (!resumed) {
        int base = call3(SYS_open, (u32)".", 0, 0);
        check(base, 105);
        check(call3(SYS_dup2, (u32)base, BASE, 0), 106);
        check(call3(SYS_close, (u32)base, 0, 0), 107);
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
            int start[4], now[4];
            check(call3(SYS_clock_gettime64, 0, (u32)start, 0), 112);
            static const int pause[2] = {0, 100000};
            do {
                check(call3(SYS_nanosleep, (u32)pause, 0, 0), 113);
                check(call3(SYS_clock_gettime64, 5, (u32)now, 0), 112);
            } while (now[0] < start[0] || (now[0] == start[0] && now[2] <= start[2]));
            decimal(now[0]);
            letter(' ');
            decimal(now[2]);
            letter('\n');
            continue;
        }
        u32 with[7] = {0}, count = 0, room = 0, lists = 0;
        char *made = strings;
        const char *word = line;
        while (*word && count < 7) {
            if (*word == '\'') {
                with[count++] = (u32)++word;
                while (*word && *word != ' ') word++;
                if (*word) *(char *)word++ = 0;
                continue;
            }
            if (*word == '>') {
                ++word;
                u32 size = amount(&word);
                if (size > WRITTEN - room) leave(108);
                for (u32 i = 0; i < size; i++) written[room + i] = 0xAA;
                with[count++] = (u32)(written + room);
                room += size;
            } else if (*word == '<') {
                with[count++] = (u32)(written + room);
                for (word++; *word && *word != ' '; word += 2) {
                    if (room == WRITTEN) leave(109);
                    written[room++] = (u8)(digit(word[0]) << 4 | digit(word[1]));
                }
            } else if (*word == '{') {
                static u32 pointers[2][64];
                u32 *to = pointers[lists++ & 1], filled = 0;
                with[count++] = (u32)to;
                ++word;
                int more = *word && *word != ' ';
                if (*word == ' ') word++;
                while (more) {
                    u32 pointer = (u32)word;
                    if (*word == '*') {
                        pointer = 1;
                    } else if (*word == '=') {
                        pointer = filled ? to[filled - 1] : 0;
                    } else if (*word == '#') {
                        ++word;
                        u32 size = amount(&word);
                        if (made + size >= strings + LONG) leave(127);
                        pointer = (u32)made;
                        for (u32 i = 0; i < size; i++) *made++ = 'x';
                        *made++ = 0;
                    }
                    if (filled == 63) leave(128);
                    to[filled++] = pointer;
                    while (*word && *word != ' ' && *word != ',') word++;
                    more = *word == ',';
                    if (*word) *(char *)word++ = 0;
                }
                to[filled] = 0;
                continue;
            } else if (*word == '^') {
                ++word;
                with[count++] = (u32)wall - amount(&word);
            } else if (*word == '[') {
                static u32 ranges[4];
                for (int i = 0; i < 4; i++) {
                    ++word;
                    ranges[i] = i % 2 ? amount(&word) : (u32)wall - amount(&word);
                }
                with[count++] = (u32)ranges;
            } else {
                with[count++] = amount(&word);
            }
            if (*word == ' ') word++;
        }
        if (with[0] == SYS_execve || with[0] == SYS_execveat) {
            keep(input, (u32)(at - input), len);
            flush();
        }
        decimal(call6(with));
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
