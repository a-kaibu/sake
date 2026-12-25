/*
 * guest/crt/msvcrt/env.h (環境の表を読み書きする関数) の証明 (CBMC。msvcrt.c と同じ動かし方)。Windows の結果と同じことは
 * guest/crtenv.golden が見る。ここでは任意の二つの短い「名前=値」を入れた後で、同じ名前の項目が一つだけで、引けば後の値に
 * なることと、大きさを確かめる写しが入れ物の外へ書かないことを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

int toupper(int c);
int tolower(int c) {
    return c >= 'A' && c <= 'Z' ? c - 'A' + 'a' : c;
}

static int reports;

void invalid_parameter(void) {
    reports++;
}

void *__CPROVER_allocate(__CPROVER_size_t size, int zero);
void *allocate(size_t n) {
    return __CPROVER_allocate(n, 0);
}

void free(void *p) {
    (void)p;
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

char *strchr(const char *s, int c) {
    for (;; s++) {
        if (*s == (char)c) {
            return (char *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
}

static char **first;
static char **table;

#define UNIT char
#define LEN strlen
#define CHR strchr
#define TABLE table
#define INITIAL first
#define FOLD(c) tolower((unsigned char)(c))
#define INITIALLY initial_byte
#define PLACE_OF byte_place
#define VALUE_OF byte_value
#define COPY byte_copy
#define STORE store_bytes
#define VALUE_INTO bytes_into
#define CHECKED_ROOM byte_room
#define PAIRED byte_pair
#include "../msvcrt/env.h"

/* 一字の名前と、0 か 1 字の値の「名前=値」。名前は = でも 0 でもない。 */
static void any_entry(char *entry) {
    char name = (char)nondet_dword();
    char value = (char)nondet_dword();
    __CPROVER_assume(name != 0 && name != '=');
    entry[0] = name;
    entry[1] = '=';
    entry[2] = value;
    entry[3] = 0;
}

/* 範囲: msvcrt の C (CBMC)。空の表へ任意の二つの項目を入れると、名前ごとに一つで、引けば後に入れた値 (値が空なら無い)。 */
/* cbmc::proof unwind(6) */
void msvcrt_env_store(void) {
    static char *empty[1] = {NULL};
    char one[4];
    char two[4];
    char name[2];
    char *found;
    size_t count = 0;
    size_t at;
    table = empty;
    first = empty;
    any_entry(one);
    any_entry(two);
    __CPROVER_assert(store_bytes(&table, one) == 1 && store_bytes(&table, two) == 1, "入る");
    for (at = 0; table[at] != NULL; at++) {
        count++;
    }
    __CPROVER_assert(count <= 2, "項目は二つまで");
    name[0] = two[0];
    name[1] = 0;
    found = byte_value(table, name);
    __CPROVER_assert((found == NULL) == (two[2] == 0), "空の値は消す");
    __CPROVER_assert(found == NULL || (found[0] == two[2] && found[1] == 0), "後の値");
    if (tolower((unsigned char)one[0]) == tolower((unsigned char)two[0])) {
        __CPROVER_assert(count == (two[2] == 0 ? 0 : 1), "同じ名前は一つ");
    }
}

/* 範囲: msvcrt の C (CBMC)。任意の大きさで値を写すと、大きさより先は変えず、要る大きさを返す。 */
/* cbmc::proof unwind(8) */
void msvcrt_env_room(void) {
    static char *empty[1] = {NULL};
    char entry[4] = "a=b";
    char to[4];
    size_t size = nondet_size();
    size_t length = 7;
    size_t at;
    int answer;
    table = empty;
    first = empty;
    __CPROVER_assume(size >= 1 && size <= 4);
    for (at = 0; at < 4; at++) {
        to[at] = '~';
    }
    store_bytes(&table, entry);
    __CPROVER_assert(byte_room(&length, to, size) == 1 && length == 0, "大きさと入れ物がある");
    answer = bytes_into(&length, to, size, "a", table);
    __CPROVER_assert(length == 2, "値は 0 を含めて 2");
    __CPROVER_assert(answer == (size >= 2 ? 0 : ERANGE), "入らなければ ERANGE");
    for (at = size; at < 4; at++) {
        __CPROVER_assert(to[at] == '~', "大きさより先は変えない");
    }
}
