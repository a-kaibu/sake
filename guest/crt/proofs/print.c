/*
 * guest/crt/msvcrt/convert.c・print.h (書式つきの書き出し) と、16 進の浮動小数点数の証明 (CBMC。msvcrt.c と同じ動かし方)。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"
#include "../msvcrt/string.c"
#include "../msvcrt/float.c"

DWORD nondet_dword(void);
int nondet_int(void);
size_t nondet_size(void);

static int error;
static int invalid_calls;

void set_errno(int value) {
    error = value;
}

void refuse(int value) {
    invalid_calls++;
    set_errno(value);
}

void invalid_parameter(void) {
    refuse(EINVAL);
}

/* 流れと割り算の関数。書き出し先は入れ物だけなので、流れへは書かない。 */
unsigned int divide(u64 *value, unsigned int base) {
    unsigned int rest = (unsigned int)(*value % base);
    *value /= base;
    return rest;
}

static int put_char(int c, FILE *stream) {
    (void)c;
    (void)stream;
    __CPROVER_assert(0, "流れへは書かない");
    return 0;
}

FILE _iob[20];

void lock_stream(FILE *stream) {
    (void)stream;
}

void unlock_stream(FILE *stream) {
    (void)stream;
}

int lend_buffer(FILE *stream) {
    (void)stream;
    return 0;
}

void return_buffer(int lent, FILE *stream) {
    (void)lent;
    (void)stream;
}

#include "../msvcrt/convert.c"
#include "../msvcrt/output.c"

/* 16 進の数字の値。 */
static u64 hex_value(char c) {
    return (u64)(c <= '9' ? c - '0' : c - 'a' + 10);
}

/* 任意の仮数を precision 桁で書いた数字を読み戻す。 */
static void hex_digits(int precision) {
    char text[32];
    int normal = nondet_int() != 0;
    u64 fraction = (((u64)nondet_dword() << 32) | nondet_dword()) & 0xFFFFFFFFFFFFFull;
    u64 mantissa = fraction | (normal ? 1ull << 52 : 0);
    int kept = precision < 13 ? precision : 13;
    u64 value;
    int at;
    to_hex(text, precision, 0, normal ? 0x3FFull << 52 | fraction : fraction);
    __CPROVER_assert(text[0] == '0' && text[1] == 'x' && text[3] == '.', "前置きと小数点");
    value = hex_value(text[2]);
    for (at = 0; at < precision; at++) {
        if (at < kept) {
            value = (value << 4) | hex_value(text[4 + at]);
        } else {
            __CPROVER_assert(text[4 + at] == '0', "13 桁より先は 0");
        }
    }
    if (kept == 13) {
        __CPROVER_assert(value == mantissa, "13 桁なら全てのビット");
    } else {
        int dropped = 4 * (13 - kept);
        u64 next = (mantissa >> (dropped - 4)) & 0xF;
        __CPROVER_assert(value == (mantissa >> dropped) + (next > 8 ? 1 : 0), "次の一桁が 8 より大きければ上げる");
    }
    __CPROVER_assert(text[4 + precision] == 'p', "数字の後は指数");
}

/* 範囲: msvcrt の C (CBMC)。%a の数字: 任意の仮数を 1・6・12・13・15 桁で書いて読み戻す。 */
/* cbmc::proof unwind(17) */
void msvcrt_hex_digits(void) {
    switch (nondet_int()) {
    case 0:
        hex_digits(1);
        break;
    case 1:
        hex_digits(6);
        break;
    case 2:
        hex_digits(12);
        break;
    case 3:
        hex_digits(13);
        break;
    default:
        hex_digits(15);
        break;
    }
}

/* 範囲: msvcrt の C (CBMC)。%a の指数: 有限の任意の 64 ビットの値を精度 0 で書いて読み戻す。 */
/* cbmc::proof unwind(8) */
void msvcrt_hex_power(void) {
    char text[16];
    u64 bits = ((u64)nondet_dword() << 32) | nondet_dword();
    int power = (int)(bits >> 52) & 0x7FF;
    int zero = (bits << 1) == 0;
    int read = 0;
    const char *p = text;
    __CPROVER_assume(power != 0x7FF);
    to_hex(text, 0, 1, bits);
    if ((bits >> 63) != 0) {
        __CPROVER_assert(*p == '-', "符号");
        p++;
    }
    __CPROVER_assert(p[0] == '0' && p[1] == 'X' && p[2] >= '0' && p[2] <= '2' && p[3] == 'P', "精度 0 は小数点を書かない");
    power = zero ? 0 : power == 0 ? -1022 : power - 1023;
    __CPROVER_assert(p[4] == (power < 0 ? '-' : '+') && p[5] != 0, "指数の符号");
    for (p += 5; *p != 0; p++) {
        read = read * 10 + (*p - '0');
    }
    __CPROVER_assert(read == (power < 0 ? -power : power), "2 の指数");
}

/* 範囲: msvcrt の C (CBMC)。一つの変換の並べ方: 幅 8・前置き 2・足す 0 が 3・本文 2 まで、12 字までの任意の大きさの入れ物。 */
/* cbmc::proof unwind(13) */
void msvcrt_piece(void) {
    char text[12];
    char before[12];
    char body[2] = {'x', 'y'};
    size_t room = nondet_size();
    size_t at;
    ByteSink sink = {NULL, text, 0, 0, 0};
    Piece piece;
    int blank;
    int total;
    piece.flags = nondet_int() & (FL_LEFT | FL_LEADZERO);
    piece.width = nondet_int();
    piece.prefix_length = nondet_int();
    piece.zeros = nondet_int();
    piece.length = nondet_int();
    piece.prefix[0] = '-';
    piece.prefix[1] = 'x';
    piece.bytes = body;
    piece.units = NULL;
    __CPROVER_assume(room <= 12 && piece.width >= 0 && piece.width <= 8 && piece.prefix_length >= 0 && piece.prefix_length <= 2);
    __CPROVER_assume(piece.zeros >= 0 && piece.zeros <= 3 && piece.length >= 0 && piece.length <= 2);
    for (at = 0; at < 12; at++) {
        before[at] = (char)nondet_dword();
        text[at] = before[at];
    }
    sink.room = room;
    put_byte_piece(&sink, &piece);
    total = piece.prefix_length + piece.zeros + piece.length;
    blank = piece.width > total ? piece.width - total : 0;
    total += blank;
    __CPROVER_assert(sink.count == ((size_t)total <= room ? total : -1) && sink.overflowed == ((size_t)total > room), "書いた字の数。入らなければ -1");
    for (at = 0; at < 12; at++) {
        int i = (int)at;
        char wanted;
        if (at >= room || i >= total) {
            wanted = before[at];
        } else {
            int left = (piece.flags & FL_LEFT) != 0;
            int zeroed = !left && (piece.flags & FL_LEADZERO) != 0;
            int zeros = piece.zeros + (zeroed ? blank : 0);
            i -= left || zeroed ? 0 : blank;
            wanted = i < 0 ? ' ' : i < piece.prefix_length ? piece.prefix[i] : i < piece.prefix_length + zeros ? '0' : i < piece.prefix_length + zeros + piece.length ? body[i - piece.prefix_length - zeros] : ' ';
        }
        __CPROVER_assert(text[at] == wanted, "空き・前置き・0・本文・空きの順に並べ、大きさより先は変えない");
    }
}

/* 範囲: msvcrt の C (CBMC)。整数の変換 d i u o x X p: 大きさ 511 までの値、精度 5 まで、印の任意の組。割り算の命令は C の割り算に置き換える。 */
/* cbmc::proof unwind(12) */
void msvcrt_whole(void) {
    static const char LETTERS[7] = {'d', 'i', 'u', 'o', 'x', 'X', 'p'};
    Piece piece;
    size_t which = nondet_size();
    int precision = nondet_int();
    unsigned int size = nondet_dword();
    int negative = nondet_int() != 0;
    int letter;
    int radix;
    int at;
    unsigned int back = 0;
    int alternate;
    __CPROVER_assume(which < 7 && size < 512 && precision >= -1 && precision <= 5);
    letter = LETTERS[which];
    radix = which < 3 ? 10 : which == 3 ? 8 : 16;
    __CPROVER_assume(!negative || (which < 2 && size != 0));
    piece.flags = nondet_int() & (FL_SIGN | FL_SIGNSP | FL_LEADZERO | FL_ALTERNATE);
    alternate = (piece.flags & FL_ALTERNATE) != 0;
    {
        int signs = piece.flags & (FL_SIGN | FL_SIGNSP);
        char sign = which >= 2 ? 0 : negative ? '-' : (signs & FL_SIGN) != 0 ? '+' : signs != 0 ? ' ' : 0;
        piece.prefix_length = 0;
        piece.zeros = 0;
        convert_whole(&piece, letter, precision, negative ? 0 - (u64)size : size);
        if (radix == 16 && alternate && size != 0) {
            __CPROVER_assert(piece.prefix_length == 2 && piece.prefix[0] == '0' && piece.prefix[1] == (letter == 'x' ? 'x' : 'X'), "16 進の前置き");
        } else {
            __CPROVER_assert(piece.prefix_length == (sign != 0) && (sign == 0 || piece.prefix[0] == sign), "符号");
        }
    }
    for (at = 0; at < piece.length; at++) {
        int c = piece.bytes[at];
        int digit = c <= '9' ? c - '0' : c - (letter == 'x' ? 'a' : 'A') + 10;
        __CPROVER_assert(digit >= 0 && digit < radix && (at != 0 || digit != 0), "基数より小さく、先頭は 0 でない");
        back = back * (unsigned int)radix + (unsigned int)digit;
    }
    __CPROVER_assert(back == size, "読み戻すと同じ値");
    __CPROVER_assert(piece.zeros + piece.length >= (precision < 0 ? 1 : precision), "精度の桁まで 0 を足す");
    __CPROVER_assert(radix != 8 || !alternate || piece.zeros > 0, "# の 8 進は 0 で始まる");
    __CPROVER_assert(precision < 0 || (piece.flags & FL_LEADZERO) == 0, "精度があれば 0 の印を外す");
}

/* 変換の無い書式を、大きさを確かめて書く。 */
static int bounded(char *text, size_t size, size_t count, int which, const char *format, ...) {
    va_list args;
    int result;
    va_start(args, format);
    result = which == 0 ? vsprintf_s(text, size, format, args) : which == 1 ? _vsnprintf_s(text, size, count, format, args) : _vsnprintf(text, size, format, args);
    va_end(args);
    return result;
}

/* 範囲: msvcrt の C (CBMC)。変換の無い長さ 3 までの書式、4 までの大きさ、4 までの数と _TRUNCATE、任意の前の中身。 */
/* cbmc::proof unwind(6) */
void msvcrt_bounded(void) {
    char text[4];
    char before[4];
    char format[4];
    size_t length = nondet_size();
    size_t size = nondet_size();
    size_t count = nondet_size();
    size_t taken;
    size_t at;
    int which = nondet_int();
    int answer;
    __CPROVER_assume(length <= 3 && size >= 1 && size <= 4 && (count <= 4 || count == UNLIMITED) && which >= 0 && which <= 2);
    for (at = 0; at < 4; at++) {
        before[at] = (char)nondet_dword();
        text[at] = before[at];
        format[at] = at < length ? (char)('a' + at) : 0;
    }
    error = 99;
    answer = bounded(text, size, count, which, format);
    for (at = size; at < 4; at++) {
        __CPROVER_assert(text[at] == before[at], "大きさより先は変えない");
    }
    if (which == 2) {
        __CPROVER_assert(answer == (length <= size ? (int)length : -1) && error == (length < size ? 99 : ERANGE) && invalid_calls == 0, "_vsnprintf は知らせない");
        __CPROVER_assert(length >= size || text[length] == 0, "入れば終わりの 0");
        return;
    }
    taken = which == 0 || count > length ? length : count;
    if (taken < length && taken < size) {
        __CPROVER_assert(answer == -1 && invalid_calls == 0 && text[taken] == 0, "数で切った文は -1 で、知らせない");
    } else if (length < size) {
        taken = length;
        __CPROVER_assert(answer == (int)length && invalid_calls == 0 && error == 99 && text[length] == 0, "入れば字の数");
    } else if (which == 1 && count == UNLIMITED) {
        taken = size - 1;
        __CPROVER_assert(answer == -1 && invalid_calls == 0 && text[size - 1] == 0, "_TRUNCATE は入るだけ");
    } else {
        __CPROVER_assert(answer == -1 && invalid_calls == 1 && error == ERANGE && text[0] == 0, "入らなければ空の列と知らせ");
        return;
    }
    for (at = 0; at < taken; at++) {
        __CPROVER_assert(text[at] == format[at], "同じ字");
    }
}

/* 範囲: msvcrt の C (CBMC)。c と s の引数の型: h・l・w の任意の組と、大文字か、書式の字の型。 */
/* cbmc::proof unwind(2) */
void msvcrt_wide_choice(void) {
    int flags = nondet_int() & (FL_SHORT | FL_LONG | FL_WIDE);
    int upper = nondet_int() != 0;
    int wide_format = nondet_int() != 0;
    int narrow = flags & FL_SHORT;
    int wide = flags & (FL_LONG | FL_WIDE);
    int got = takes_wide(flags, upper, wide_format);
    if (flags == 0) {
        __CPROVER_assert(got == (upper ? !wide_format : wide_format), "印が無ければ、小文字は書式の字、大文字は逆の字");
    } else if (wide_format) {
        __CPROVER_assert(got == !narrow, "広い字の書式では h が勝つ");
    } else {
        __CPROVER_assert(got == (wide != 0), "狭い字の書式では l と w が勝つ");
    }
}
