// 標準入力の一行ずつのシステムコールを呼び、答えと書かれた所を一行ずつ書く。
//
// 行は、空白で区切った番号と引数。引数は、数 (十進、負も)、`'名前` (0 で終わる文字列の番地)、`>長さ` (0xAA で埋めた、書かれる所の番地)、
// `<十六進` (その内容の、読み書きされる所の番地)、`^長さ` (その長さの先に触れられない番地が続く所の番地。内容は行をまたいで残る)、
// `[長さ:長さ,長さ:長さ` (二つの範囲の並びの番地。範囲は、触れられない番地までの長さと、範囲の長さ)。
// `~` だけの行は、これまでに残ったどの時刻よりも壁時計が進むのを待ち、その時刻を書く。
// `@` だけの行は、記述子 3 以上を閉じ、umask を 022 にし、始めのディレクトリに新しいディレクトリを作って入る。
#include "linux.h"

enum { ROOM = 1 << 23, ANSWER = 1 << 16, BASE = 1000, WRITTEN = 1 << 14, WALL = 1 << 17 };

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
#ifdef __aarch64__
static sword invoke(const word *with) { return call6(with[0], with[1], with[2], with[3], with[4], with[5], with[6]); }

// i386 の古いシステムコールの、Arm64 での形。
enum { HERE = -100, SYS_clock_gettime64 = SYS_clock_gettime };
static sword make(const char *name) { return call3(SYS_mkdirat, (word)HERE, (word)name, 0700); }
static sword opened(const char *name) { return call4(SYS_openat, (word)HERE, (word)name, 0, 0); }
static sword copy(word from, word to) { return call3(SYS_dup3, from, to, 0); }
#else
static sword make(const char *name) { return call3(SYS_mkdir, (word)name, 0700, 0); }
static sword opened(const char *name) { return call3(SYS_open, (word)name, 0, 0); }
static sword copy(word from, word to) { return call3(SYS_dup2, from, to, 0); }

static sword invoke(const word *with) {
    sword result;
    __asm__ volatile("push %%ebp\n mov 24(%%edi), %%ebp\n mov (%%edi), %%eax\n mov 20(%%edi), %%edi\n int $0x80\n pop %%ebp"
                     : "=a"(result), "+D"(with) : "b"(with[1]), "c"(with[2]), "d"(with[3]), "S"(with[4]) : "memory", "cc");
    return result;
}
#endif

// 新しい場面。
static void fresh(void) {
    static char name[] = "c000000";
    for (int i = 6; ++name[i] > '9'; i--) name[i] = '0';
    check(call3(SYS_close_range, 3, BASE - 1, 0), 100);
    call3(SYS_umask, 022, 0, 0);
    check(call3(SYS_fchdir, BASE, 0, 0), 101);
    check(make(name), 102);
    check(call3(SYS_chdir, (word)name, 0, 0), 103);
}

int start(word *stack) {
    (void)stack;
    // 読み手の無いパイプへの書き込みは、止まらずに EPIPE を答える (SIG_IGN = 1)。
    static const word ignore[5] = {1};
    check(call4(SYS_rt_sigaction, 13, (word)ignore, 0, 8), 110);
    char *input = (char *)map(0, ROOM, 3, 0x22, (word)-1);
    out = (char *)map(0, ANSWER, 3, 0x22, (word)-1);
    u32 len = 0;
    for (sword got; (got = call3(SYS_read, 0, (word)input + len, ROOM - 1 - len)); len += (u32)got) check(got, 104);
    // 触れられないページの手前まで続く場所。
    char *wall = (char *)map(0, WALL + 4096, 3, 0x22, (word)-1);
    for (u32 i = 0; i < WALL; i++) wall[i] = (char)(i * 7 + (i >> 8));
    wall += WALL;
    check(call3(SYS_munmap, (word)wall, 4096, 0), 111);
    sword base = opened(".");
    check(base, 105);
    check(copy((word)base, BASE), 106);
    check(call3(SYS_close, (word)base, 0, 0), 107);
    char *at = input;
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
        u32 count = 0, room = 0;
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
