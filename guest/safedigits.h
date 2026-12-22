/*
 * 長さを確かめる、数を文字列にする関数 (`_itoa_s` の仲間) のゲストの型紙。UNIT と関数の名前を決めた crtsafenum.c・wcssafenum.c が取り込む。
 *
 * 入れ物は呼ぶ前に `~` で埋め、行には先頭の 12 単位を書く。行は `札=答え印:入れ物` の並び (印と入れ物の形は safecall.h)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define ROOM 12
#define WHOLE 72
#include "safecall.h"

IMPORT int INT_S(int value, UNIT *text, size_t size, int base);
IMPORT int LONG_S(long value, UNIT *text, size_t size, int base);
IMPORT int ULONG_S(unsigned long value, UNIT *text, size_t size, int base);
IMPORT int I64_S(long long value, UNIT *text, size_t size, int base);
IMPORT int U64_S(unsigned long long value, UNIT *text, size_t size, int base);

static UNIT whole[WHOLE];

static const int BASES[8] = {-1, 0, 1, 2, 10, 16, 36, 37};
static const long long VALUES[9] = {0, 1, -1, 35, -36, 123, -123, 0x80000000ll, (long long)0x8000000000000000ull};

typedef int (*Call)(long long value, size_t size, int base);
static int call_int(long long value, size_t size, int base) { return INT_S((int)value, whole, size, base); }
static int call_long(long long value, size_t size, int base) { return LONG_S((long)value, whole, size, base); }
static int call_ulong(long long value, size_t size, int base) { return ULONG_S((unsigned long)value, whole, size, base); }
static int call_i64(long long value, size_t size, int base) { return I64_S(value, whole, size, base); }
static int call_u64(long long value, size_t size, int base) { return U64_S((unsigned long long)value, whole, size, base); }

/* 一度呼び、答えと、終わりの 0 までの長さ (無ければ WHOLE) と、入れ物の先頭と、書いた最後の場所を行に足す。 */
static int one(Call call, long long value, size_t size, int base) {
    DWORD at, last = 0;
    int answer;
    for (at = 0; at < WHOLE; at++) {
        whole[at] = '~';
    }
    begin();
    answer = call(value, size, base);
    for (at = 0; at < WHOLE; at++) {
        if (whole[at] != '~') {
            last = at + 1;
        }
        if (at < ROOM) {
            buffer[at] = whole[at];
        }
    }
    add(' ');
    add_number(size);
    add('>');
    add_number(last);
    add_answer(answer);
    return answer;
}

/* `札.<値の番号>.<基数>` に、入れ物の大きさ 0 から 4 と、初めて収まる大きさの一つ前・ちょうど・一つ後の答えを並べる。 */
static void grid(const char *label, Call call) {
    DWORD value, base, size, fits;
    for (value = 0; value < 9; value++) {
        for (base = 0; base < 8; base++) {
            add_text(label);
            add('.');
            add_number(value);
            add('.');
            add_number((DWORD)BASES[base]);
            add('=');
            for (size = 0; size < 5; size++) {
                one(call, VALUES[value], size, BASES[base]);
            }
            for (fits = 5; fits < WHOLE - 1; fits++) {
                begin();
                if (call(VALUES[value], fits, BASES[base]) == 0) {
                    break;
                }
            }
            for (size = fits - 1; size <= fits + 1; size++) {
                one(call, VALUES[value], size, BASES[base]);
            }
            finish();
        }
    }
}

static UNIT *fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = '~';
    }
    return buffer;
}

ROW(int_null, INT_S(1, NULL, 4, 10))
ROW(int_null_zero, INT_S(1, NULL, 0, 10))
ROW(int_huge, answered(INT_S(12, fresh(), 0xFFFFFFFFu, 10)))
ROW(long_null, LONG_S(1, NULL, 4, 10))
ROW(ulong_null, ULONG_S(1, NULL, 4, 10))
ROW(i64_null, I64_S(1, NULL, 4, 10))
ROW(u64_null, U64_S(1, NULL, 4, 10))

static const Case CASES[] = {
    NAMED(int_null), NAMED(int_null_zero), NAMED(int_huge), NAMED(long_null), NAMED(ulong_null), NAMED(i64_null), NAMED(u64_null),
};

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    grid("int", call_int);
    grid("long", call_long);
    grid("ulong", call_ulong);
    grid("i64", call_i64);
    grid("u64", call_u64);
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put(NAME ": end\r\n");
    ExitProcess(42);
}
