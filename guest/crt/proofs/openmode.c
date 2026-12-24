/*
 * guest/crt/msvcrt/openmode.c (fopen の開き方の字) の証明 (CBMC。msvcrt.c と同じ動かし方)。任意の 4 字までの列を、測った決まり
 * (guest/crtmode.golden・crtopened.golden) をそのまま書いた判定と比べる。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

int _commode;
static int invalid_calls;

void invalid_parameter(void) {
    invalid_calls++;
}

/* 文字列の関数の答え。証明する列は短く、符号化の名前と一致しない。 */
size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

int strncmp(const char *a, const char *b, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        if (a[at] != b[at]) {
            return 1;
        }
        if (a[at] == 0) {
            return 0;
        }
    }
    return 0;
}

int _strnicmp(const char *a, const char *b, size_t n) {
    return strncmp(a, b, n);
}

#include "../msvcrt/openmode.c"

/* 続きの字の組。0 は組でない字 (繰り返せる)、-1 は読めない字。 */
static int group_of(char c) {
    switch (c) {
    case '+':
        return 1;
    case 'b':
    case 't':
        return 2;
    case 'c':
    case 'n':
        return 3;
    case 'S':
    case 'R':
        return 4;
    case 'T':
        return 5;
    case 'D':
        return 6;
    case ' ':
    case 'N':
    case 'a':
    case 'w':
        return 0;
    default:
        return -1;
    }
}

/* 範囲: msvcrt の C (CBMC)。長さ 4 までの任意の開き方を、測った字の組の決まりと比べる。文字の符号化の名前 (ccs=) を除く。 */
/* cbmc::proof unwind(7) */
void msvcrt_open_mode(void) {
    char mode[5];
    size_t length = nondet_size();
    size_t at;
    size_t start = 0;
    char seen[7] = {0};
    int again = 0;
    int bad = 0;
    int flags = 0;
    int stream_flags = 0;
    int parsed;
    __CPROVER_assume(length <= 4);
    for (at = 0; at < length; at++) {
        mode[at] = (char)nondet_dword();
        __CPROVER_assume(mode[at] != 0);
    }
    mode[length] = 0;
    while (start < length && mode[start] == ' ') {
        start++;
    }
    bad = !(mode[start] == 'r' || mode[start] == 'w' || mode[start] == 'a');
    for (at = start + 1; at < length; at++) {
        int group = group_of(mode[at]);
        if (again ? mode[at] != ' ' : group < 0) {
            bad = 1;
            break;
        }
        if (group > 0 && !again) {
            again = seen[group] != 0;
            seen[group] = again ? seen[group] : mode[at];
        }
    }
    parsed = parse_mode(mode, &flags, &stream_flags);
    __CPROVER_assert(parsed == (bad ? MODE_BAD : MODE_OK) && invalid_calls == bad, "読める列だけを読み、読めなければ一度知らせる");
    if (!bad) {
        int first = mode[start];
        int both = seen[1] != 0;
        __CPROVER_assert((flags & (O_RDONLY | O_WRONLY | O_RDWR)) == (both ? O_RDWR : first == 'r' ? O_RDONLY : O_WRONLY), "読み書き");
        __CPROVER_assert((flags & (O_CREAT | O_TRUNC | O_APPEND)) == (first == 'r' ? 0 : first == 'w' ? O_CREAT | O_TRUNC : O_CREAT | O_APPEND), "作り方");
        __CPROVER_assert((flags & (O_TEXT | O_BINARY)) == (seen[2] == 'b' ? O_BINARY : seen[2] == 't' ? O_TEXT : 0), "先の b か t");
        __CPROVER_assert((flags & (O_SEQUENTIAL | O_RANDOM)) == (seen[4] == 'S' ? O_SEQUENTIAL : seen[4] == 'R' ? O_RANDOM : 0), "先の S か R");
        __CPROVER_assert(((flags & O_SHORT_LIVED) != 0) == (seen[5] != 0) && ((flags & O_TEMPORARY) != 0) == (seen[6] != 0), "T と D");
        __CPROVER_assert(stream_flags == ((both ? IORW : first == 'r' ? IOREAD : IOWRT) | (seen[3] == 'c' ? IOCOMMIT : 0)), "流れの印");
    }
}
