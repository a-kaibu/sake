/*
 * guest/crt/msvcrt/ の文字列・文字の種類・数・二分探索の証明 (CBMC。`sake-ci kani` が Kani に同梱の cbmc で一つずつ動かす)。ビルドする DLL と同じ本体を取り込み、スレッドごとのデータ、確保、kernel32 の関数だけをここで置く。
 *
 * 証明の印: `/\* cbmc::proof unwind(回る回数の上限) *\/` の次の行が `void 名前(void) {`。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"
#include "../msvcrt/string.c"
#include "../msvcrt/ctype.c"
#include "../msvcrt/number.c"
#include "../msvcrt/sort.c"

DWORD nondet_dword(void);
int nondet_int(void);
size_t nondet_size(void);

/* スレッドごとのデータと、引数の誤りの数。 */
static ThreadData data;
static int invalid_calls;

ThreadData *thread_data(void) {
    return &data;
}

void set_errno(int value) {
    data.error = value;
}

void refuse(int error) {
    invalid_calls++;
    set_errno(error);
}

void invalid_parameter(void) {
    refuse(EINVAL);
}

/* 確保は一度だけ使う場所を渡すか、断る。 */
static u64 block[2];

void *malloc(size_t n) {
    __CPROVER_assert(n <= sizeof(block), "証明の列の写しが収まる");
    return nondet_int() ? (void *)block : NULL;
}

/* 止めた使い方の先へは進まない。 */
static int may_stop;

void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    __CPROVER_assert(may_stop, "扱う範囲では止めない");
    __CPROVER_assume(0);
}

/* OS の表の、任意の答え。 */
static WCHAR os_kinds;
static WCHAR os_unit;

BOOL WINAPI GetStringTypeW(DWORD kind, const WCHAR *text, int count, WCHAR *types) {
    __CPROVER_assert(kind == 1 && count == 1 && *text >= 0x100 && *text != 0xFFFF, "OS の表は 0x100 から 0xFFFE だけ");
    os_unit = *text;
    *types = os_kinds;
    return TRUE;
}

/* 番号 error の引数の誤りとして一度知らせ、答えが wanted であること。 */
#define REFUSED_AS(number, wanted) \
    do { \
        invalid_calls = 0; \
        data.error = 0; \
        __CPROVER_assert((wanted) && invalid_calls == 1 && data.error == (number), "引数の誤りとして一度知らせる"); \
    } while (0)
#define REFUSED(wanted) REFUSED_AS(EINVAL, wanted)

#define PROVES(name) bytes_##name
#include "../msvcrt/bytes.h"
#define set_of_none ""
#include "text.h"
#include "safe.h"
#include "../msvcrt/unnamed.h"
#undef PROVES

#undef set_of_none
#define PROVES(name) units_##name
#include "../msvcrt/units.h"
#define set_of_none ((const WCHAR[1]){0})
#include "text.h"
#include "safe.h"
#include "../msvcrt/unnamed.h"
#undef PROVES

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と長さ 2 までの任意の集合、任意の数。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_spans(void) {
    bytes_spans();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列、長さ 2 までの探す列、任意の単位。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_finds(void) {
    bytes_finds();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列の組と 4 までの数。 */
/* cbmc::proof unwind(6) */
void msvcrt_bytes_compares(void) {
    bytes_compares();
}

/* 範囲: msvcrt の C (CBMC)。長さ 2 までの元の列、長さ 3 までの足す列、4 までの数、任意の前の中身。確保 (allocate) の中を除く。 */
/* cbmc::proof unwind(9) */
void msvcrt_bytes_copies(void) {
    bytes_copies();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と 1 つまでの区切りの、続けた三回の呼び出し。スレッドごとのデータの置き方を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_tokens(void) {
    bytes_tokens();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_folds(void) {
    bytes_folds();
}

/* 範囲: msvcrt の C (CBMC)。NULL の列と、0 と 2 から 36 の外の任意の基数。知らせる文 (OutputDebugStringA) を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_refuses(void) {
    bytes_refuses();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。基数はバイトで 0 と 2 から 36 の全て、16 ビットの単位で 0・2・8・10・16・36。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_reads(void) {
    bytes_reads();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。基数は reads と同じ。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_reads_far(void) {
    bytes_reads_far();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_reads_ten(void) {
    bytes_reads_ten();
}

/* 範囲: msvcrt の C (CBMC)。大きさ 63 までの値 (基数 10 は負も) と 2 から 37 の任意の基数。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(8) */
void msvcrt_bytes_writes(void) {
    bytes_writes();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と長さ 2 までの任意の集合、任意の数。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_spans(void) {
    units_spans();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列、長さ 2 までの探す列、任意の単位。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_finds(void) {
    units_finds();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列の組と 4 までの数。 */
/* cbmc::proof unwind(6) */
void msvcrt_units_compares(void) {
    units_compares();
}

/* 範囲: msvcrt の C (CBMC)。長さ 2 までの元の列、長さ 3 までの足す列、4 までの数、任意の前の中身。確保 (allocate) の中を除く。 */
/* cbmc::proof unwind(9) */
void msvcrt_units_copies(void) {
    units_copies();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と 1 つまでの区切りの、続けた三回の呼び出し。スレッドごとのデータの置き方を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_tokens(void) {
    units_tokens();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_folds(void) {
    units_folds();
}

/* 範囲: msvcrt の C (CBMC)。NULL の列と、0 と 2 から 36 の外の任意の基数。知らせる文 (OutputDebugStringA) を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_refuses(void) {
    units_refuses();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。基数はバイトで 0 と 2 から 36 の全て、16 ビットの単位で 0・2・8・10・16・36。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_reads(void) {
    units_reads();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。基数は reads と同じ。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_reads_far(void) {
    units_reads_far();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列。OS の文字の種類の表は任意。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_reads_ten(void) {
    units_reads_ten();
}

/* 範囲: msvcrt の C (CBMC)。大きさ 63 までの値 (基数 10 は負も) と 2 から 37 の任意の基数。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(8) */
void msvcrt_units_writes(void) {
    units_writes();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と 3 バイトの任意の組、任意の数。 */
/* cbmc::proof unwind(6) */
void msvcrt_bytes_only(void) {
    char text[4];
    char kept[4];
    size_t length = bytes_any(text, 3);
    unsigned char a[3];
    unsigned char b[3];
    size_t n = nondet_size();
    size_t at;
    int wanted = 0;
    for (at = 0; at < 4; at++) {
        kept[at] = at <= length ? text[at] : 0;
    }
    __CPROVER_assert(_strrev(text) == text, "渡した列を返す");
    for (at = 0; at < length; at++) {
        __CPROVER_assert(text[at] == kept[length - 1 - at], "逆の順");
    }
    __CPROVER_assert(text[length] == 0, "終わりは同じ所");
    __CPROVER_assert(__strncnt(text, n) == (n < length ? n : length), "__strncnt は NLEN と同じ");
    __CPROVER_assert(_strcmpi(text, kept) == _stricmp(text, kept), "_strcmpi は _stricmp と同じ");
    for (at = 0; at < 3; at++) {
        a[at] = (unsigned char)nondet_dword();
        b[at] = (unsigned char)nondet_dword();
    }
    __CPROVER_assume(n <= 3);
    for (at = 0; at < n && wanted == 0; at++) {
        wanted = SIGN_OF(tolower(a[at]), tolower(b[at]));
    }
    __CPROVER_assert(_memicmp(a, b, n) == wanted && _memicmp_l(a, b, n, NULL) == wanted, "0 で止まらず n バイトを比べる");
    __CPROVER_assert(_memicmp(NULL, NULL, 0) == 0 && _wcsnicmp(NULL, NULL, 0) == 0, "数が 0 なら引数を見ない");
    REFUSED(_memicmp(NULL, b, 1) == NOT_COMPARED);
    REFUSED(_memicmp(a, NULL, 1) == NOT_COMPARED);
    REFUSED(_strnicmp(NULL, NULL, 0) == NOT_COMPARED);
    n = nondet_size();
    __CPROVER_assume(n > 0x7FFFFFFFu);
    REFUSED(_strnicmp(text, text, n) == NOT_COMPARED);
}

/* first から last までか。 */
static int within(int c, int first, int last) {
    return c >= first && c <= last;
}

/* 範囲: msvcrt の C (CBMC)。-128 から 255 の全ての値と任意の印。 */
/* cbmc::proof unwind(4) */
void msvcrt_kinds(void) {
    int c = nondet_int();
    int mask = nondet_int();
    int upper = within(c, 'A', 'Z') ? 0x001 : 0;
    int lower = within(c, 'a', 'z') ? 0x002 : 0;
    int digit = within(c, '0', '9') ? 0x004 : 0;
    int space = within(c, 9, 13) || c == ' ' ? 0x008 : 0;
    int punct = within(c, 0x21, 0x7E) && !upper && !lower && !digit ? 0x010 : 0;
    int control = within(c, 0, 0x1F) || c == 0x7F ? 0x020 : 0;
    int blank = c == ' ' ? 0x040 : 0;
    int hex = digit || within(c, 'A', 'F') || within(c, 'a', 'f') ? 0x080 : 0;
    may_stop = !within(c, -128, 255);
    __CPROVER_assert(_isctype(c, mask) == ((upper | lower | digit | space | punct | control | blank | hex) & mask), "表の値と印の論理積");
    __CPROVER_assert(within(c, -128, 255) && __pctype_func()[c] == _isctype(c, 0xFFFF), "表は同じ値");
    __CPROVER_assert(isupper(c) == upper && islower(c) == lower && isdigit(c) == digit && isspace(c) == space && ispunct(c) == punct, "一つの種類");
    __CPROVER_assert(iscntrl(c) == control && isxdigit(c) == hex, "制御と 16 進の数字");
    __CPROVER_assert(isalpha(c) == (upper | lower) && isalnum(c) == (upper | lower | digit), "英字と英数字");
    __CPROVER_assert(isgraph(c) == (upper | lower | digit | punct) && isprint(c) == (upper | lower | digit | punct | blank), "見える字");
}

/* 範囲: msvcrt の C (CBMC)。-128 から 255 の外の全ての値。 */
/* cbmc::proof unwind(4) */
void msvcrt_kinds_stop(void) {
    int c = nondet_int();
    __CPROVER_assume(!within(c, -128, 255));
    may_stop = 1;
    _isctype(c, nondet_int());
    __CPROVER_assert(0, "表の外の値は必ず止まる");
}

/* 範囲: msvcrt の C (CBMC)。全ての値 (確かめずに写す _tolower・_toupper は大きさ 0x10000 まで)。 */
/* cbmc::proof unwind(4) */
void msvcrt_folds(void) {
    int c = nondet_int();
    WCHAR unit = (WCHAR)nondet_dword();
    __CPROVER_assert(tolower(c) == (within(c, 'A', 'Z') ? c + 0x20 : c) && toupper(c) == (within(c, 'a', 'z') ? c - 0x20 : c), "ASCII の英字だけを写す");
    __CPROVER_assert(towlower(unit) == (WCHAR)tolower(unit) && towupper(unit) == (WCHAR)toupper(unit), "16 ビットの単位も同じ");
    __CPROVER_assert(__isascii(c) == within(c, 0, 0x7F), "0 から 0x7F");
    __CPROVER_assume(within(c, -0x10000, 0x10000));
    __CPROVER_assert(_tolower(c) == c + 0x20 && _toupper(c) == c - 0x20, "確かめずに足し引きする");
}

/* 範囲: msvcrt の C (CBMC)。全ての単位と任意の印、OS の表の任意の答え。 */
/* cbmc::proof unwind(4) */
void msvcrt_unit_kinds(void) {
    WCHAR unit = (WCHAR)nondet_dword();
    WCHAR mask = (WCHAR)nondet_dword();
    int got;
    os_kinds = (WCHAR)nondet_dword();
    got = iswctype(unit, mask);
    if (unit == 0xFFFF) {
        __CPROVER_assert(got == 0, "WEOF は 0");
    } else if (unit >= 0x100) {
        __CPROVER_assert(got == (os_kinds & mask) && os_unit == unit, "0x100 からは OS の表");
    } else {
        int wanted = unit < 0x80 ? _isctype(unit, 0xFFFF) : unit_kinds[unit];
        wanted |= isalpha(unit) ? 0x100 : 0;
        wanted |= unit == 9 ? 0x040 : 0;
        __CPROVER_assert(got == (wanted & mask), "ASCII はバイトの表に英字と空きの印を足したもの");
    }
    __CPROVER_assert(iswalpha(unit) == iswctype(unit, 0x103) && iswdigit(unit) == iswctype(unit, 4) && iswspace(unit) == iswctype(unit, 8), "一つの印");
}

/* 十字の並びの初め (guest/wcsdigits.golden・wcsdigith.golden の行)。 */
static const WCHAR zeros[17] = {0x0660, 0x06F0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0C66, 0x0CE6,
                                0x0D66, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x17E0, 0x1810, 0xFF10};

/* 範囲: msvcrt の C (CBMC)。全ての単位の数字の値。 */
/* cbmc::proof unwind(18) */
void msvcrt_unit_digits(void) {
    int c = (WCHAR)nondet_dword();
    unsigned int got = unit_digit(c);
    size_t at;
    int found = 0;
    for (at = 0; at < sizeof(zeros) / sizeof(zeros[0]); at++) {
        if (within(c, zeros[at], zeros[at] + 9)) {
            found = 1;
            __CPROVER_assert(got == (unsigned int)(c - zeros[at]), "十字の並びの中の位置");
        }
    }
    if (c < 0x80) {
        found = 1;
        __CPROVER_assert(got == byte_digit(c), "ASCII はバイトと同じ");
    }
    __CPROVER_assert(found || got == NO_DIGIT, "他は数字でない");
}

/* 範囲: msvcrt の C (CBMC)。基数 16 の、任意の 64 ビットの値と 32・64 ビットの二つの上限。 */
/* cbmc::proof unwind(4) */
void msvcrt_append_digit(void) {
    u64 number = ((u64)nondet_dword() << 32) | nondet_dword();
    u64 most = nondet_int() ? WIDTH32.unsigned_max : WIDTH64.unsigned_max;
    u64 before = number;
    unsigned int digit = nondet_dword();
    __CPROVER_assume(number <= most && digit < 16);
    if (append_digit(&number, 16, digit, most)) {
        __CPROVER_assert(before <= (most >> 4) && number == ((before << 4) | digit), "基数 16 の桁を足す");
    } else {
        __CPROVER_assert(before > (most >> 4) && number == before, "越えるなら変えない");
    }
}

/* 範囲: msvcrt の C (CBMC)。任意の 64 ビットの値を 16 で割る。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(4) */
void msvcrt_divide(void) {
    u64 value = ((u64)nondet_dword() << 32) | nondet_dword();
    u64 before = value;
    unsigned int rest = divide(&value, 16);
    __CPROVER_assert(value == before >> 4 && rest == (before & 15), "上の語の余りを下の語へ渡す");
}

/* 範囲: msvcrt の C (CBMC)。絶対値は全ての値、商と余りは -32 から 31 の組。 */
/* cbmc::proof unwind(4) */
void msvcrt_quotients(void) {
    int value = nondet_int();
    int by = nondet_int();
    Quotient got;
    __CPROVER_assert(abs(value) == (value < 0 ? (int)(0u - (unsigned int)value) : value) && labs(value) == abs(value), "INT_MIN はそのまま");
    __CPROVER_assume(within(value, -32, 31) && within(by, -32, 31) && by != 0);
    got = div(value, by);
    __CPROVER_assert(got.quotient * by + got.remainder == value, "商と余りで元の値");
    __CPROVER_assert(abs(got.remainder) < abs(by) && (got.remainder == 0 || (got.remainder < 0) == (value < 0)), "0 の向きへ丸める");
    got = ldiv(value, by);
    __CPROVER_assert(got.quotient == div(value, by).quotient && got.remainder == div(value, by).remainder, "ldiv は div と同じ");
}

/* 二分探索が見た番地。 */
static const unsigned char *searched_first;
static size_t searched_count;

static int __cdecl by_byte(const void *key, const void *item) {
    __CPROVER_assert((const unsigned char *)item >= searched_first && (const unsigned char *)item < searched_first + searched_count, "要素だけを見る");
    return (int)*(const unsigned char *)key - (int)*(const unsigned char *)item;
}

/* 範囲: msvcrt の C (CBMC)。6 個までの任意の並んだバイトと任意の鍵。 */
/* cbmc::proof unwind(8) */
void msvcrt_bsearch(void) {
    unsigned char items[6];
    unsigned char key = (unsigned char)nondet_dword();
    size_t count = nondet_size();
    size_t at;
    int present = 0;
    const unsigned char *got;
    __CPROVER_assume(count <= 6);
    for (at = 0; at < count; at++) {
        items[at] = (unsigned char)nondet_dword();
        __CPROVER_assume(at == 0 || items[at - 1] <= items[at]);
        present |= items[at] == key;
    }
    searched_first = items;
    searched_count = count;
    got = (const unsigned char *)bsearch(&key, items, count, 1, by_byte);
    __CPROVER_assert(present ? got != NULL && *got == key : got == NULL, "在る要素を見つけ、無ければ NULL");
    __CPROVER_assert(bsearch(&key, NULL, 0, 1, by_byte) == NULL, "要素が無ければ列を見ない");
    REFUSED(bsearch(&key, NULL, 1, 1, by_byte) == NULL);
    REFUSED(bsearch(&key, items, count, 0, by_byte) == NULL);
    REFUSED(bsearch(&key, items, count, 1, NULL) == NULL);
}

/* 範囲: msvcrt の C (CBMC)。4 までの大きさ、長さ 3 までの任意の列、4 までの数と WHOLE・_TRUNCATE、任意の前の中身。 */
/* cbmc::proof unwind(6) */
void msvcrt_bytes_safe_copies(void) {
    bytes_safe_copies();
}

/* 範囲: msvcrt の C (CBMC)。4 までの大きさ、任意の前の中身、長さ 3 までの任意の列、4 までの数と WHOLE・_TRUNCATE。 */
/* cbmc::proof unwind(6) */
void msvcrt_bytes_safe_appends(void) {
    bytes_safe_appends();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と 1 つまでの区切りの続けた二回の呼び出しを、strtok と比べる。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_safe_tokens(void) {
    bytes_safe_tokens();
}

/* 範囲: msvcrt の C (CBMC)。NULL と 0 の大きさ、2 から 36 の外の任意の基数。知らせる文 (OutputDebugStringA) を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_bytes_safe_refuses(void) {
    bytes_safe_refuses();
}

/* 範囲: msvcrt の C (CBMC)。大きさ 63 までの値 (基数 10 は負も)、2 から 36 の任意の基数、8 までの大きさを、_i64toa と比べる。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(9) */
void msvcrt_bytes_safe_writes(void) {
    bytes_safe_writes();
}

/* 範囲: msvcrt の C (CBMC)。4 までの大きさ、長さ 3 までの任意の列、4 までの数と WHOLE・_TRUNCATE、任意の前の中身。 */
/* cbmc::proof unwind(6) */
void msvcrt_units_safe_copies(void) {
    units_safe_copies();
}

/* 範囲: msvcrt の C (CBMC)。4 までの大きさ、任意の前の中身、長さ 3 までの任意の列、4 までの数と WHOLE・_TRUNCATE。 */
/* cbmc::proof unwind(6) */
void msvcrt_units_safe_appends(void) {
    units_safe_appends();
}

/* 範囲: msvcrt の C (CBMC)。長さ 3 までの任意の列と 1 つまでの区切りの続けた二回の呼び出しを、wcstok と比べる。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_safe_tokens(void) {
    units_safe_tokens();
}

/* 範囲: msvcrt の C (CBMC)。NULL と 0 の大きさ、2 から 36 の外の任意の基数。知らせる文 (OutputDebugStringA) を除く。 */
/* cbmc::proof unwind(5) */
void msvcrt_units_safe_refuses(void) {
    units_safe_refuses();
}

/* 範囲: msvcrt の C (CBMC)。大きさ 63 までの値 (基数 10 は負も)、2 から 36 の任意の基数、8 までの大きさを、_i64tow と比べる。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(9) */
void msvcrt_units_safe_writes(void) {
    units_safe_writes();
}

/* 範囲: msvcrt の C (CBMC)。4 バイトまでの大きさと 5 バイトまでの数の任意の中身。重なりは 1 バイト先へ 3 バイトまで。 */
/* cbmc::proof unwind(6) */
void msvcrt_safe_memory(void) {
    unsigned char to[4];
    unsigned char before[4];
    unsigned char from[4];
    size_t size = nondet_size();
    size_t count = nondet_size();
    size_t at;
    int answer;
    int moves = nondet_int();
    __CPROVER_assume(size <= 4 && count <= 5);
    for (at = 0; at < 4; at++) {
        before[at] = (unsigned char)nondet_dword();
        to[at] = before[at];
        from[at] = (unsigned char)nondet_dword();
    }
    __CPROVER_assert(memcpy_s(NULL, size, NULL, 0) == 0 && memmove_s(NULL, size, NULL, 0) == 0, "数が 0 なら引数を見ない");
    invalid_calls = 0;
    answer = moves ? memmove_s(to, size, from, count) : memcpy_s(to, size, from, count);
    __CPROVER_assert(answer == (count <= size ? 0 : ERANGE) && invalid_calls == (count > size), "入らなければ ERANGE");
    for (at = 0; at < 4; at++) {
        unsigned char wanted = count <= size ? (at < count ? from[at] : before[at]) : (moves || at >= size ? before[at] : 0);
        __CPROVER_assert(to[at] == wanted, "入れば写し、入らなければ memcpy_s は大きさだけ 0 にし、memmove_s は触れない");
    }
    REFUSED(memcpy_s(NULL, size, from, 1) == EINVAL);
    REFUSED(memmove_s(to, size, NULL, 1) == EINVAL);
    REFUSED(memcpy_s(to, size, NULL, 1) == EINVAL && (size == 0 || to[size - 1] == 0));
    for (at = 0; at < 4; at++) {
        to[at] = from[at];
    }
    __CPROVER_assume(count <= 3);
    __CPROVER_assert(memmove_s(to + 1, 3, to, count) == 0, "重なってもよい");
    for (at = 0; at < count; at++) {
        __CPROVER_assert(to[at + 1] == from[at], "重なる前の中身を写す");
    }
}
