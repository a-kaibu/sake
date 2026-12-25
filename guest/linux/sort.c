// 標準入力の行を並べ替えて書く。入力は brk で、行の表は mmap で広げる。
#include "linux.h"

static int less(const char *a, const char *b) {
    while (*a != '\n' && *a == *b) a++, b++;
    if (*b == '\n') return 0;
    return *a == '\n' || (u8)*a < (u8)*b;
}

// 再帰で分けて混ぜる (同じ行の順を保つ)。
static void sort(const char **lines, const char **spare, word count) {
    if (count < 2) return;
    word half = count / 2, a = 0, b = half;
    sort(lines, spare, half);
    sort(lines + half, spare, count - half);
    for (word i = 0; i < count; i++) spare[i] = b == count || (a < half && !less(lines[b], lines[a])) ? lines[a++] : lines[b++];
    for (word i = 0; i < count; i++) lines[i] = spare[i];
}

int start(word *stack) {
    (void)stack;
    char *input = (char *)call3(SYS_brk, 0, 0, 0);
    word len = 0, room = 0, count = 0;
    for (;;) {
        if (len + 1 >= room) {
            room += 65536;
            if (call3(SYS_brk, (word)input + room, 0, 0) != (sword)((word)input + room)) return 1;
        }
        sword got = call3(SYS_read, 0, (word)input + len, room - len - 1);
        if (got < 0) return 1;
        if (got == 0) break;
        len += (word)got;
    }
    if (len == 0) return 0;
    if (input[len - 1] != '\n') input[len++] = '\n';
    for (word i = 0; i < len; i++) count += input[i] == '\n';
    word bytes = count * 2 * sizeof(char *);
    sword table = (sword)map(0, bytes, 3, 0x22, (word)-1);
    if (table < 0 && table > -4096) return 1;
    const char **lines = (const char **)table;
    const char *at = input;
    for (word i = 0; i < count; i++) {
        lines[i] = at;
        while (*at != '\n') at++;
        at++;
    }
    sort(lines, lines + count, count);
    char *out = (char *)map(0, len, 3, 0x22, (word)-1), *to = out;
    for (word i = 0; i < count; i++) {
        const char *from = lines[i];
        do *to++ = *from; while (*from++ != '\n');
    }
    put(out, len);
    if (call3(SYS_munmap, (word)out, len, 0) || call3(SYS_munmap, (word)lines, bytes, 0)) return 1;
    return 0;
}
