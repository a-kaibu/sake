/*
 * guest/crt/msvcrt/tmpnam.c の証明 (CBMC)。Windows の結果と同じことは guest/crttmpnam.golden が見る。ここでは、番号を
 * 使い切る境目 (ゲストの命令の上限では呼べない所) を、任意のプロセスの番号と任意のファイルの有無で示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);

static int taken_count;
static int held;

void lock_number(int number) {
    (void)number;
    held++;
}

void unlock_number(int number) {
    (void)number;
    held--;
}

DWORD WINAPI GetCurrentProcessId(void) {
    return nondet_dword();
}

DWORD WINAPI GetFileAttributesA(const char *name) {
    (void)name;
    if (nondet_dword() != 0) {
        return 0xFFFFFFFFu;
    }
    taken_count++;
    return 0x80u;
}

static ThreadData thread;

ThreadData *thread_data(void) {
    return &thread;
}

void *memcpy(void *to, const void *from, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        ((char *)to)[at] = ((const char *)from)[at];
    }
    return to;
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

#include "../msvcrt/tmpnam.c"

/* 範囲: msvcrt の C (CBMC)。任意のプロセスの番号と、任意の番号。 */
/* cbmc::proof unwind(17) */
void msvcrt_tmpnam_name_fits(void) {
    char name[TEMP_NAME_ROOM];
    DWORD number = nondet_dword();
    size_t length;
    __CPROVER_assume(number < TEMP_NAMES);
    temp_name_of(name, nondet_dword(), number);
    length = strlen(name);
    __CPROVER_assert(length >= 4 && length <= 13, "Windows の L_tmpnam に収まる");
    __CPROVER_assert(name[0] == '\\' && name[1] == 's', "頭の字");
}

/* 範囲: msvcrt の C (CBMC)。残りが 3 個以下の番号から、任意のプロセスの番号と任意のファイルの有無。 */
/* cbmc::proof unwind(17) */
void msvcrt_tmpnam_stops_at_end(void) {
    char to[TEMP_NAME_ROOM];
    char *got;
    DWORD next = nondet_dword();
    unsigned int before;
    __CPROVER_assume(next >= TEMP_NAMES - 3 && next <= TEMP_NAMES);
    narrow_next = next;
    before = narrow_next;
    to[0] = 'z';
    got = tmpnam(nondet_dword() != 0 ? to : NULL);
    __CPROVER_assert(narrow_next <= TEMP_NAMES, "番号は増え過ぎない");
    __CPROVER_assert(held == 0, "錠を返す");
    if (got == NULL || (got == to && to[0] == 'z')) {
        __CPROVER_assert(narrow_next == TEMP_NAMES, "書かないのは使い切った時だけ");
    } else {
        __CPROVER_assert(narrow_next == before + (unsigned int)taken_count + 1, "在る名前だけを飛ばす");
    }
}
