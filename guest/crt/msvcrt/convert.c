#include "internal.h"

/* ---- 書式つきの書き出しの、一つの変換 -------------------------------------------------------- */

/* msvcrt の _output の変換 (d i u o x X p c C s S n e E f g G a A)。値を読んで、書く部品にする。書式の字の型と書き出し先は
 * print.h が決め、ここは狭い字の書式と広い字の書式で同じ。 */

typedef __builtin_va_list va_list;
#define va_start(list, last) __builtin_va_start(list, last)
#define va_arg(list, type) __builtin_va_arg(list, type)
#define va_end(list) __builtin_va_end(list)

#define FL_SIGN 0x0001
#define FL_SIGNSP 0x0002
#define FL_LEFT 0x0004
#define FL_LEADZERO 0x0008
#define FL_LONG 0x0010
#define FL_SHORT 0x0020
#define FL_WIDE 0x0040
#define FL_ALTERNATE 0x0080
#define FL_I64 0x8000

/* 精度の上限 (msvcrt の MAXPRECISION)。これより大きい精度は 512 と読む。 */
#define MAX_PRECISION 512
/* f の最も長い文字 (整数の 309 桁、小数点、精度、符号) が収まる大きさ。 */
#define FLOAT_BUFFER 900

/* 書式の一つの変換の、文字の前に書いた指定。精度が無ければ -1。 */
typedef struct {
    int flags;
    int width;
    int precision;
} Spec;

/* 変換の答え: 幅を足す印、前に置く字、前に足す 0 の数、本文。本文は bytes か units のどちらか。 */
typedef struct {
    int flags;
    int width;
    int prefix_length;
    int zeros;
    int length;
    const char *bytes;
    const WCHAR *units;
    char prefix[2];
    WCHAR unit;
    char work[FLOAT_BUFFER];
} Piece;

/* convert の答え。 */
typedef enum {
    /* 部品を書く。 */
    CONVERTED,
    /* 変換の字でない。 */
    UNKNOWN_LETTER,
    /* %n と、長さが奇数の広い字の計数つきの文字列。Windows の msvcrt は受け付けない。 */
    REFUSED_LETTER,
} Conversion;

/* 符号つきの値の前に置く字。 */
static void sign_prefix(Piece *piece, int negative) {
    char sign = negative ? '-' : (piece->flags & FL_SIGN) != 0 ? '+' : (piece->flags & FL_SIGNSP) != 0 ? ' ' : 0;
    if (sign != 0) {
        piece->prefix[0] = sign;
        piece->prefix_length = 1;
    }
}

/* 整数。精度の桁まで 0 を前に足し、精度があれば 0 の印を外す。値が 0 なら # の 0x を付けない。 */
static void convert_whole(Piece *piece, int letter, int precision, u64 number) {
    unsigned int radix = letter == 'o' ? 8 : letter == 'x' || letter == 'X' || letter == 'p' ? 16 : 10;
    int above_nine = (letter == 'x' ? 'a' : 'A') - 10;
    char *at = piece->work + 32;
    if (letter == 'd' || letter == 'i') {
        int negative = (long long)number < 0;
        sign_prefix(piece, negative);
        number = negative ? 0 - number : number;
    }
    if (precision < 0) {
        precision = 1;
    } else {
        piece->flags &= ~FL_LEADZERO;
    }
    if (radix == 16 && (piece->flags & FL_ALTERNATE) != 0 && number != 0) {
        piece->prefix[0] = '0';
        piece->prefix[1] = letter == 'x' ? 'x' : 'X';
        piece->prefix_length = 2;
    }
    while (number != 0) {
        int digit = (int)divide(&number, radix);
        *--at = (char)(digit > 9 ? digit + above_nine : digit + '0');
    }
    piece->bytes = at;
    piece->length = (int)(piece->work + 32 - at);
    piece->zeros = precision > piece->length ? precision - piece->length : 0;
    if (radix == 8 && (piece->flags & FL_ALTERNATE) != 0 && piece->zeros == 0) {
        piece->zeros = 1;
    }
}

static void convert_real(Piece *piece, int letter, int precision, double value) {
    format_float(piece->work, (char)letter, precision < 0 ? 6 : precision, (piece->flags & FL_ALTERNATE) != 0, value);
    piece->bytes = piece->work;
    sign_prefix(piece, piece->work[0] == '-');
    if (piece->work[0] == '-') {
        piece->bytes++;
    }
    piece->length = (int)strlen(piece->bytes);
}

/* 文字列。NULL は "(null)"。精度は読む単位の数の上限。 */
static void convert_text(Piece *piece, int wide, int precision, const void *text) {
    size_t most = precision < 0 ? 0x7FFFFFFFu : (size_t)precision;
    if (text == NULL) {
        text = "(null)";
        wide = 0;
    }
    if (wide) {
        piece->units = (const WCHAR *)text;
        piece->length = (int)wcsnlen(piece->units, most);
    } else {
        piece->bytes = (const char *)text;
        piece->length = (int)strnlen(piece->bytes, most);
    }
}

/* c と s の引数が広い字か。大文字は書式の字の型と逆の型で、h・l・w がその型を決める。両方の印があれば、書式の字の型と逆になる。 */
static int takes_wide(int flags, int upper, int wide_format) {
    int narrow = (flags & FL_SHORT) != 0;
    int wide = (flags & (FL_LONG | FL_WIDE)) != 0;
    if (narrow == wide) {
        return narrow ? !wide_format : upper != wide_format;
    }
    return wide;
}

/* 計数つきの文字列 (Windows の ANSI_STRING と UNICODE_STRING)。length はバイト数。 */
typedef struct {
    unsigned short length;
    unsigned short most;
    const void *text;
} Counted;

/* 計数つきの文字列。広い字なのは w の印があるときだけで、精度は使わない。広い字で長さが奇数なら引数の誤り。 */
static Conversion convert_counted(Piece *piece, int wide, const Counted *counted) {
    if (counted == NULL || counted->text == NULL) {
        convert_text(piece, 0, -1, NULL);
        return CONVERTED;
    }
    if (!wide) {
        piece->bytes = (const char *)counted->text;
        piece->length = counted->length;
        return CONVERTED;
    }
    if (counted->length % 2 != 0) {
        return REFUSED_LETTER;
    }
    piece->units = (const WCHAR *)counted->text;
    piece->length = counted->length / 2;
    return CONVERTED;
}

static u64 whole_argument(int flags, int is_signed, va_list *args) {
    int value;
    if ((flags & FL_I64) != 0) {
        return va_arg(*args, u64);
    }
    value = va_arg(*args, int);
    if ((flags & FL_SHORT) != 0) {
        return is_signed ? (u64)(long long)(short)value : (u64)(unsigned short)value;
    }
    return is_signed ? (u64)(long long)value : (u64)(unsigned int)value;
}

/* letter の変換を *piece にする。wide_format は書式が広い字か。 */
static Conversion convert(Piece *piece, const Spec *spec, int letter, int wide_format, va_list *args) {
    int precision = spec->precision > MAX_PRECISION ? MAX_PRECISION : spec->precision;
    piece->flags = spec->flags;
    piece->width = spec->width;
    piece->prefix_length = 0;
    piece->zeros = 0;
    piece->units = NULL;
    switch (letter) {
    case 'c':
    case 'C':
        piece->length = 1;
        if (takes_wide(spec->flags, letter == 'C', wide_format)) {
            piece->unit = (WCHAR)va_arg(*args, int);
            piece->units = &piece->unit;
        } else {
            piece->work[0] = (char)va_arg(*args, int);
            piece->bytes = piece->work;
        }
        return CONVERTED;
    case 's':
    case 'S':
        convert_text(piece, takes_wide(spec->flags, letter == 'S', wide_format), spec->precision, va_arg(*args, const void *));
        return CONVERTED;
    case 'd':
    case 'i':
        convert_whole(piece, letter, precision, whole_argument(spec->flags, 1, args));
        return CONVERTED;
    case 'u':
    case 'o':
    case 'x':
    case 'X':
        convert_whole(piece, letter, precision, whole_argument(spec->flags, 0, args));
        return CONVERTED;
    case 'p':
        /* ポインタの桁を全部書く (32 ビットは 8 桁、64 ビットは 16 桁)。 */
        convert_whole(piece, letter, 2 * (int)sizeof(void *), whole_argument(sizeof(void *) == 8 ? spec->flags | FL_I64 : spec->flags, 0, args));
        return CONVERTED;
    case 'e':
    case 'E':
    case 'f':
    case 'g':
    case 'G':
    case 'a':
    case 'A':
        convert_real(piece, letter, precision, va_arg(*args, double));
        return CONVERTED;
    case 'Z':
        return convert_counted(piece, (spec->flags & FL_WIDE) != 0, va_arg(*args, const Counted *));
    case 'n':
        return REFUSED_LETTER;
    default:
        return UNKNOWN_LETTER;
    }
}
