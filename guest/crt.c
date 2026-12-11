/*
 * C のランタイムの縦断シナリオ (msvcrt.dll): メモリと文字列の関数の返す値 (比べた結果の値そのもの、
 * 返す指し先の位置)、"C" のロケールの文字の種類と大文字・小文字の変換を -1 から 255 の全ての値で、
 * 確保 (0 バイト、揃え、0 で埋めること、広げても中身が残ること、0 への縮め、大きすぎる要求、
 * 確保と解放を交えた多くの塊の中身) を書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印。 */
int _fltused = 0;

static void signed_line(const char *name, int value) {
    line(name, (DWORD)value);
}

/* 指し先の、元の列の先頭からの位置 (NULL なら 0xFFFFFFFF)。 */
static void at_line(const char *name, const void *found, const void *base) {
    line(name, found == NULL ? 0xFFFFFFFFu : (DWORD)((const char *)found - (const char *)base));
}

static void strings(void) {
    char buffer[32];
    char text[] = "abcabc";
    char *copy;
    int i;
    signed_line("strlen.empty", (int)strlen(""));
    signed_line("strlen.word", (int)strlen("sake"));
    signed_line("strcmp.equal", strcmp("abc", "abc"));
    signed_line("strcmp.less", strcmp("abc", "abd"));
    signed_line("strcmp.greater", strcmp("abd", "abc"));
    signed_line("strcmp.prefix", strcmp("ab", "abc"));
    signed_line("strcmp.high", strcmp("\x80", "\x7f"));
    signed_line("strcmp.far", strcmp("a", "z"));
    signed_line("strncmp.within", strncmp("abcx", "abcy", 3));
    signed_line("strncmp.differs", strncmp("abcx", "abcy", 4));
    signed_line("strncmp.far", strncmp("a", "z", 1));
    signed_line("strncmp.zero", strncmp("a", "b", 0));
    signed_line("strncmp.high", strncmp("\x80", "\x01", 1));
    signed_line("memcmp.equal", memcmp("abc", "abc", 3));
    signed_line("memcmp.less", memcmp("ab\x01", "ab\x02", 3));
    signed_line("memcmp.far", memcmp("a", "z", 1));
    signed_line("memcmp.high", memcmp("\x80", "\x01", 1));
    signed_line("stricmp.equal", _stricmp("SaKe", "sAkE"));
    signed_line("stricmp.less", _stricmp("ABC", "abd"));
    signed_line("stricmp.bracket", _stricmp("a", "["));
    signed_line("stricmp.prefix", _stricmp("ab", "ABC"));
    signed_line("stricmp.high", _stricmp("\xE0", "\x01"));
    at_line("strchr.found", strchr(text, 'c'), text);
    at_line("strchr.terminator", strchr(text, 0), text);
    at_line("strchr.missing", strchr(text, 'z'), text);
    at_line("strchr.wide_value", strchr(text, 0x162), text);
    at_line("strrchr.found", strrchr(text, 'b'), text);
    at_line("strrchr.terminator", strrchr(text, 0), text);
    at_line("strrchr.missing", strrchr(text, 'z'), text);
    at_line("strstr.found", strstr(text, "ca"), text);
    at_line("strstr.empty", strstr(text, ""), text);
    at_line("strstr.missing", strstr(text, "cb"), text);
    at_line("memchr.found", memchr(text, 'c', 6), text);
    at_line("memchr.short", memchr(text, 'c', 2), text);
    at_line("memchr.wide_value", memchr(text, 0x163, 6), text);
    memset(buffer, 0x1FF & 0x7F, sizeof(buffer));
    strncpy(buffer, "ab", 5);
    line("strncpy.padded", (DWORD)(buffer[0] | buffer[1] << 8 | buffer[2] << 16 | buffer[4] << 24));
    line("strncpy.after", (DWORD)(unsigned char)buffer[5]);
    strncpy(buffer, "abcdef", 3);
    line("strncpy.cut", (DWORD)(unsigned char)buffer[3]);
    strcpy(buffer, "sa");
    strcat(buffer, "ke");
    signed_line("strcat.length", (int)strlen(buffer));
    signed_line("strcat.compare", strcmp(buffer, "sake"));
    memset(buffer, 0x161, 4);
    line("memset.low_byte", (DWORD)(unsigned char)buffer[0]);
    for (i = 0; i < 10; i++) {
        buffer[i] = (char)('0' + i);
    }
    memmove(buffer + 2, buffer, 6);
    signed_line("memmove.forward", memcmp(buffer, "01012345", 8));
    memmove(buffer, buffer + 3, 5);
    signed_line("memmove.backward", memcmp(buffer, "12345", 5));
    memcpy(buffer, "copy", 5);
    signed_line("memcpy.copied", strcmp(buffer, "copy"));
    strcpy(buffer, "duplicate");
    copy = _strdup(buffer);
    signed_line("strdup.compare", strcmp(copy, buffer));
    line("strdup.distinct", (DWORD)(copy != buffer));
    free(copy);
}

static void characters(void) {
    DWORD lower = 0, upper = 0, space = 0, hex = 0;
    int c;
    for (c = -1; c <= 255; c++) {
        lower = lower * 31u + (DWORD)tolower(c);
        upper = upper * 31u + (DWORD)toupper(c);
        space = space * 31u + (DWORD)isspace(c);
        hex = hex * 31u + (DWORD)isxdigit(c);
    }
    line("ctype.tolower", lower);
    line("ctype.toupper", upper);
    line("ctype.isspace", space);
    line("ctype.isxdigit", hex);
    signed_line("ctype.isspace.tab", isspace('\t'));
    signed_line("ctype.isspace.space", isspace(' '));
    signed_line("ctype.isspace.letter", isspace('a'));
    signed_line("ctype.isxdigit.digit", isxdigit('7'));
    signed_line("ctype.isxdigit.upper", isxdigit('F'));
    signed_line("ctype.isxdigit.letter", isxdigit('g'));
    signed_line("ctype.tolower.eof", tolower(-1));
    signed_line("ctype.toupper.high", toupper(0xE0));
    signed_line("ctype.toupper.wide", toupper(0x161));
    signed_line("ctype.tolower.wide", tolower(0x141));
}

static DWORD seed = 7u;

static DWORD next_random(void) {
    seed = seed * 1103515245u + 12345u;
    return seed >> 8;
}

#define SLOTS 64

static void allocation(void) {
    unsigned char *slots[SLOTS];
    DWORD sizes[SLOTS];
    DWORD misaligned = 0, failed = 0, damaged = 0;
    unsigned char *p;
    unsigned char *grown;
    int i, round;
    p = (unsigned char *)malloc(0);
    line("malloc.zero", (DWORD)(p != NULL));
    free(p);
    free(NULL);
    p = (unsigned char *)calloc(100, 3);
    for (i = 0; i < 300; i++) {
        damaged |= p[i];
    }
    line("calloc.zeroed", damaged);
    for (i = 0; i < 300; i++) {
        p[i] = (unsigned char)i;
    }
    grown = (unsigned char *)realloc(p, 5000);
    damaged = 0;
    for (i = 0; i < 300; i++) {
        damaged |= (DWORD)(grown[i] != (unsigned char)i);
    }
    line("realloc.kept", (DWORD)(damaged == 0));
    line("realloc.zero", (DWORD)(realloc(grown, 0) == NULL));
    p = (unsigned char *)realloc(NULL, 16);
    line("realloc.null", (DWORD)(p != NULL));
    free(p);
    line("calloc.overflow", (DWORD)(calloc(0x10000u, 0x10001u) == NULL));
    line("malloc.huge", (DWORD)(malloc(0xFFFFFFF0u) == NULL));
    for (i = 0; i < SLOTS; i++) {
        slots[i] = NULL;
        sizes[i] = 0;
    }
    damaged = 0;
    for (round = 0; round < 600; round++) {
        int slot = (int)(next_random() % SLOTS);
        if (slots[slot] != NULL) {
            DWORD k;
            for (k = 0; k < sizes[slot]; k++) {
                damaged |= (DWORD)(slots[slot][k] != (unsigned char)(slot + k));
            }
            free(slots[slot]);
            slots[slot] = NULL;
        } else {
            DWORD size = next_random() % 1500u + 1u;
            DWORD k;
            slots[slot] = (unsigned char *)malloc(size);
            if (slots[slot] == NULL) {
                failed++;
                continue;
            }
            misaligned |= (DWORD)slots[slot] & 7u;
            sizes[slot] = size;
            for (k = 0; k < size; k++) {
                slots[slot][k] = (unsigned char)(slot + k);
            }
        }
    }
    for (i = 0; i < SLOTS; i++) {
        free(slots[i]);
    }
    line("malloc.misaligned", misaligned);
    line("malloc.failed", failed);
    line("malloc.damaged", damaged);
}

/* 数を読み、値・読み終えた位置・errno を三つの行で書く。 */
static void number_lines(const char *name, const char *text, int base, int is_unsigned) {
    char *end = NULL;
    DWORD value;
    char label[48];
    DWORD n = 0;
    *_errno() = 0;
    value = is_unsigned ? (DWORD)strtoul(text, &end, base) : (DWORD)strtol(text, &end, base);
    while (name[n] != 0 && n < 40) {
        label[n] = name[n];
        n++;
    }
    label[n] = 0;
    line(label, value);
    strcpy(label + n, ".end");
    line(label, (DWORD)(end - text));
    strcpy(label + n, ".errno");
    line(label, (DWORD)*_errno());
}

/* 64 ビットの数を読み、上下の半分・読み終えた位置・errno を書く。 */
static void wide_lines(const char *high, const char *low, const char *errno_name, const char *text, int base, int is_unsigned) {
    char *end = NULL;
    unsigned long long value;
    *_errno() = 0;
    value = is_unsigned ? _strtoui64(text, &end, base) : (unsigned long long)_strtoi64(text, &end, base);
    line(high, (DWORD)(value >> 32));
    line(low, (DWORD)value);
    line(errno_name, (DWORD)*_errno() | (DWORD)(end - text) << 8);
}

static void wide_numbers(void) {
    long long a;
    wide_lines("strtoi64.big.high", "strtoi64.big.low", "strtoi64.big.errno_end", "  -1234567890123", 10, 0);
    wide_lines("strtoi64.max.high", "strtoi64.max.low", "strtoi64.max.errno_end", "9223372036854775807", 10, 0);
    wide_lines("strtoi64.over.high", "strtoi64.over.low", "strtoi64.over.errno_end", "9223372036854775808", 10, 0);
    wide_lines("strtoi64.min.high", "strtoi64.min.low", "strtoi64.min.errno_end", "-9223372036854775808", 10, 0);
    wide_lines("strtoi64.under.high", "strtoi64.under.low", "strtoi64.under.errno_end", "-9223372036854775809", 10, 0);
    wide_lines("strtoi64.hex.high", "strtoi64.hex.low", "strtoi64.hex.errno_end", "0x7fffFFFF0", 0, 0);
    wide_lines("strtoui64.max.high", "strtoui64.max.low", "strtoui64.max.errno_end", "18446744073709551615", 10, 1);
    wide_lines("strtoui64.over.high", "strtoui64.over.low", "strtoui64.over.errno_end", "18446744073709551616", 10, 1);
    wide_lines("strtoui64.negative.high", "strtoui64.negative.low", "strtoui64.negative.errno_end", "-2", 10, 1);
    wide_lines("strtoui64.base36.high", "strtoui64.base36.low", "strtoui64.base36.errno_end", "3w5e11264sgsf", 36, 1);
    wide_lines("strtoui64.base36_over.high", "strtoui64.base36_over.low", "strtoui64.base36_over.errno_end", "3w5e11264sgsg", 36, 1);
    a = _atoi64(" -42");
    line("atoi64.high", (DWORD)((unsigned long long)a >> 32));
    line("atoi64.low", (DWORD)a);
    *_errno() = 0;
    a = _atoi64("99999999999999999999");
    line("atoi64.over.high", (DWORD)((unsigned long long)a >> 32));
    line("atoi64.over.low", (DWORD)a);
    line("atoi64.over.errno", (DWORD)*_errno());
}

static void numbers(void) {
    number_lines("strtol.signed", "  -123abc", 10, 0);
    number_lines("strtol.hex_prefix", "0x1A", 0, 0);
    number_lines("strtol.octal", "077", 0, 0);
    number_lines("strtol.prefix_only", "0x", 16, 0);
    number_lines("strtol.prefix_only_auto", "0xg", 0, 0);
    number_lines("strtol.zero", "0", 0, 0);
    number_lines("strtol.base36", "Zz", 36, 0);
    number_lines("strtol.max", "2147483647", 10, 0);
    number_lines("strtol.over", "2147483648", 10, 0);
    number_lines("strtol.min", "-2147483648", 10, 0);
    number_lines("strtol.under", "-2147483649", 10, 0);
    number_lines("strtol.far_over", "99999999999999999999x", 10, 0);
    number_lines("strtol.empty", "", 10, 0);
    number_lines("strtol.sign_only", "  +", 10, 0);
    number_lines("strtol.tab", "\t\n\v\f\r 5", 10, 0);
    number_lines("strtoul.negative", "-1", 10, 1);
    number_lines("strtoul.max", "4294967295", 10, 1);
    number_lines("strtoul.over", "4294967296", 10, 1);
    number_lines("strtoul.negative_over", "-4294967296", 10, 1);
    number_lines("strtoul.binary", " 12", 2, 1);
    *_errno() = 0;
    signed_line("atoi.digits", atoi("  42xyz"));
    signed_line("atoi.negative", atoi("-17"));
    signed_line("atoi.over", atoi("99999999999"));
    signed_line("atoi.over.errno", *_errno());
    signed_line("atol.under", (int)atol("-99999999999"));
}

static DWORD thread_errno, thread_rand;

static DWORD WINAPI other_thread(LPVOID parameter) {
    (void)parameter;
    thread_errno = (DWORD)*_errno();
    *_errno() = 99;
    thread_rand = (DWORD)rand();
    return 0;
}

static void per_thread(void) {
    DWORD hash = 0;
    int i;
    HANDLE thread;
    SetLastError(0x77u);
    *_errno() = 5;
    line("errno.keeps_last_error", GetLastError());
    for (i = 0; i < 5; i++) {
        hash = hash * 31u + (DWORD)rand();
    }
    line("rand.first", hash);
    srand(42);
    hash = 0;
    for (i = 0; i < 100; i++) {
        hash = hash * 31u + (DWORD)rand();
    }
    line("rand.seed42", hash);
    srand(0);
    signed_line("rand.seed0", rand());
    thread = CreateThread(NULL, 0, other_thread, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    line("errno.thread.fresh", thread_errno);
    signed_line("errno.thread.mine", *_errno());
    signed_line("rand.thread.first", (int)thread_rand);
}

typedef struct {
    int key;
    int tag;
} Item;

static DWORD comparisons;

static int __cdecl by_key(const void *a, const void *b) {
    comparisons++;
    return ((const Item *)a)->key - ((const Item *)b)->key;
}

/* count 個を鍵 (多くが等しい) で並べ、比べた回数と、並んだ順の札の混ぜた値を書く。 */
static void sort_lines(const char *calls, const char *order, int count, int keys) {
    static Item items[300];
    DWORD hash = 0, unsorted = 0;
    int i;
    seed = 11u;
    for (i = 0; i < count; i++) {
        items[i].key = (int)(next_random() % (DWORD)keys);
        items[i].tag = i;
    }
    comparisons = 0;
    qsort(items, (size_t)count, sizeof(Item), by_key);
    for (i = 0; i < count; i++) {
        hash = hash * 31u + (DWORD)items[i].tag;
        if (i > 0 && items[i - 1].key > items[i].key) {
            unsorted++;
        }
    }
    line(calls, comparisons);
    line(order, hash);
    if (unsorted != 0) {
        line("qsort.unsorted", unsorted);
    }
}

static void sorting(void) {
    sort_lines("qsort.small.calls", "qsort.small.order", 7, 3);
    sort_lines("qsort.ties.calls", "qsort.ties.order", 300, 5);
    sort_lines("qsort.spread.calls", "qsort.spread.order", 300, 100000);
    comparisons = 0;
    qsort(NULL, 0, sizeof(Item), by_key);
    line("qsort.empty.calls", comparisons);
}


/* strtod: 値のビット (上下)・読み終えた位置・errno を書く。 */
static void double_lines(const char *name, const char *text) {
    char *end = NULL;
    double value;
    DWORD bits[2];
    char label[48];
    DWORD n = 0;
    *_errno() = 0;
    value = strtod(text, &end);
    memcpy(bits, &value, sizeof(bits));
    while (name[n] != 0 && n < 40) {
        label[n] = name[n];
        n++;
    }
    label[n] = 0;
    strcpy(label + n, ".high");
    line(label, bits[1]);
    strcpy(label + n, ".low");
    line(label, bits[0]);
    strcpy(label + n, ".end");
    line(label, (DWORD)(end - text));
    strcpy(label + n, ".errno");
    line(label, (DWORD)*_errno());
}

static void float_reading(void) {
    double_lines("strtod.plain", "12.5xyz");
    double_lines("strtod.spaced", "  +2.5e2z");
    double_lines("strtod.exponent_empty", "1e");
    double_lines("strtod.exponent_sign", "1e+");
    double_lines("strtod.exponent_bad", "1e-x");
    double_lines("strtod.exponent_no_digit", "1ex");
    double_lines("strtod.dot_only", ".");
    double_lines("strtod.no_digits", "abc");
    double_lines("strtod.empty", "");
    double_lines("strtod.sign_only", "-");
    double_lines("strtod.hex_like", "0x10");
    double_lines("strtod.over", "1e309");
    double_lines("strtod.under", "1e-400");
    double_lines("strtod.trailing_space", "  1 2");
    double_lines("strtod.dot_lead", ".5e1r");
    double_lines("strtod.dot_trail", "5.e1r");
    double_lines("strtod.d_exponent", "1d3x");
}

/* strtok: 切り出した列の位置と中身、使い果たした後の NULL、区切りだけの列。 */
static void tokenizing(void) {
    char input[64];
    char *token;
    strcpy(input, "  alpha,,beta gamma  ");
    token = strtok(input, " ,");
    signed_line("strtok.first.cmp", strcmp(token, "alpha"));
    at_line("strtok.first.pos", token, input);
    token = strtok(NULL, " ,");
    signed_line("strtok.second.cmp", strcmp(token, "beta"));
    at_line("strtok.second.pos", token, input);
    token = strtok(NULL, " ,");
    signed_line("strtok.third.cmp", strcmp(token, "gamma"));
    token = strtok(NULL, " ,");
    line("strtok.exhausted", (DWORD)(token == NULL));
    strcpy(input, ",,");
    line("strtok.only_delims", (DWORD)(strtok(input, ",") == NULL));
    input[0] = 0;
    line("strtok.empty", (DWORD)(strtok(input, ",") == NULL));
    strcpy(input, "abc");
    token = strtok(input, ",");
    line("strtok.whole.pos_zero", (DWORD)(token == input));
    line("strtok.whole.then_null", (DWORD)(strtok(NULL, ",") == NULL));
    strcpy(input, "axb c");
    token = strtok(input, "x");
    signed_line("strtok.change_first", strcmp(token, "a"));
    token = strtok(NULL, " ");
    signed_line("strtok.change_second", strcmp(token, "b"));
    strcpy(input, "a;;b");
    token = strtok(input, ";");
    signed_line("strtok.runs_first", strcmp(token, "a"));
    token = strtok(NULL, ";");
    signed_line("strtok.runs_second", strcmp(token, "b"));
}

/* 文字列の中身の乱雑さ (順に掛けて足す)。 */
static DWORD text_hash(const char *text) {
    DWORD hash = 0;
    while (*text != 0) {
        hash = hash * 31u + (DWORD)(unsigned char)*text;
        text++;
    }
    return hash;
}

/* sprintf: 返す数と、書いた列の中身と終端。 */
static void formatted(void) {
    char buffer[160];
    int result;
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "abc");
    signed_line("sprintf.plain.result", result);
    signed_line("sprintf.plain.cmp", strcmp(buffer, "abc"));
    line("sprintf.plain.nul", (DWORD)(unsigned char)buffer[3]);
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%d|%5d|%-5d|%05d|%+d|% d", 42, 42, 42, 42, 42, 42);
    signed_line("sprintf.int.result", result);
    line("sprintf.int.hash", text_hash(buffer));
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%x|%X|%#x|%o|%#o|%u", 0xabc, 0xabc, 0xabc, 511, 511, 4000000000u);
    signed_line("sprintf.base.result", result);
    line("sprintf.base.hash", text_hash(buffer));
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%.3s|%8s|%-8s|%c|%%", "abcdef", "xy", "xy", 'q');
    signed_line("sprintf.text.result", result);
    line("sprintf.text.hash", text_hash(buffer));
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%.1f|%.15g|%e", 0.5, 0.1, 12345.678);
    signed_line("sprintf.float.result", result);
    line("sprintf.float.hash", text_hash(buffer));
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%i|%I64d|%hd", -7, -1234567890123ll, 0x12345);
    signed_line("sprintf.sizes.result", result);
    line("sprintf.sizes.hash", text_hash(buffer));
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "a%n", (void *)0);
    signed_line("sprintf.n.result", result);
    line("sprintf.n.zero", (DWORD)(unsigned char)buffer[0]);
    memset(buffer, 'X', sizeof(buffer));
    result = sprintf(buffer, "%s", (char *)0);
    signed_line("sprintf.null_s.result", result);
    line("sprintf.null_s.hash", text_hash(buffer));
}

/* vsprintf: 可変引数を束ねて渡す。 */
static int vsprintf_wrap(char *buffer, const char *format, ...) {
    int result;
    __builtin_va_list args;
    __builtin_va_start(args, format);
    result = vsprintf(buffer, format, (void *)args);
    __builtin_va_end(args);
    return result;
}

static void formatted_va(void) {
    char buffer[160];
    int result;
    memset(buffer, 'X', sizeof(buffer));
    result = vsprintf_wrap(buffer, "%d-%s", 7, "va");
    signed_line("vsprintf.mixed.result", result);
    signed_line("vsprintf.mixed.cmp", strcmp(buffer, "7-va"));
}

void entry(void) {

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crt: start\r\n");
    float_reading();
    tokenizing();
    formatted();
    formatted_va();
    strings();
    characters();
    allocation();
    numbers();
    wide_numbers();
    per_thread();
    sorting();
    put("crt: done\r\n");
    ExitProcess(42);
}
