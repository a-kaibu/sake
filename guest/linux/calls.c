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
    static char name[] = "c000000";
    for (int i = 6; ++name[i] > '9'; i--) name[i] = '0';
    check(call3(SYS_close_range, 3, BASE - 1, 0), 100);
    call3(SYS_umask, 022, 0, 0);
    check(call3(SYS_fchdir, BASE, 0, 0), 101);
    check(call3(SYS_mkdir, (u32)name, 0700, 0), 102);
    check(call3(SYS_chdir, (u32)name, 0, 0), 103);
}

int start(word *stack) {
    (void)stack;
    // 読み手の無いパイプへの書き込みは、止まらずに EPIPE を答える (SIG_IGN = 1)。
    static const u32 ignore[5] = {1};
    check(call4(SYS_rt_sigaction, 13, (u32)ignore, 0, 8), 110);
    char *input = (char *)call5(SYS_mmap2, 0, ROOM, 3, 0x22, (u32)-1);
    out = (char *)call5(SYS_mmap2, 0, ANSWER, 3, 0x22, (u32)-1);
    u32 len = 0;
    for (int got; (got = call3(SYS_read, 0, (u32)input + len, ROOM - 1 - len)); len += (u32)got) check(got, 104);
    // 触れられないページの手前まで続く場所。
    char *wall = (char *)call5(SYS_mmap2, 0, WALL + 4096, 3, 0x22, (u32)-1);
    for (u32 i = 0; i < WALL; i++) wall[i] = (char)(i * 7 + (i >> 8));
    wall += WALL;
    check(call3(SYS_munmap, (u32)wall, 4096, 0), 111);
    int base = call3(SYS_open, (u32)".", 0, 0);
    check(base, 105);
    check(call3(SYS_dup2, (u32)base, BASE, 0), 106);
    check(call3(SYS_close, (u32)base, 0, 0), 107);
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
        u32 with[7] = {0}, count = 0, room = 0;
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
