#include "internal.h"

/* ---- 書式つきの書き出し (fprintf・vfprintf) --------------------------------------------------- */

/* msvcrt の _output と同じ: 印 (- + 空白 # 0)、幅と精度 (* を含む)、大きさ (h・l・I64・I32・I)、変換
 * (d i u o x X c s p % e E f g G)。L は読み飛ばし、ll は I64 と同じ。% と知らない変換の文字は幅を使わずに
 * その文字を書く。%n は書き込まずに -1 を返す。数は精度の桁まで 0 を前に足し、精度が
 * あれば 0 の印を外す。値が 0 なら # の 0x を付けない。浮動小数点数の桁は float.c。広い文字は呼ぶ側が止める。 */

#define FL_SIGN 0x0001
#define FL_SIGNSP 0x0002
#define FL_LEFT 0x0004
#define FL_LEADZERO 0x0008
#define FL_LONG 0x0010
#define FL_SHORT 0x0020
#define FL_SIGNED 0x0040
#define FL_ALTERNATE 0x0080
#define FL_NEGATIVE 0x0100
#define FL_FORCEOCTAL 0x0200
#define FL_I64 0x8000

typedef __builtin_va_list va_list;
#define va_start(list, last) __builtin_va_start(list, last)
#define va_arg(list, type) __builtin_va_arg(list, type)
#define va_end(list) __builtin_va_end(list)

/* 書き出し先と、書いた文字の数 (失敗したら -1)。memory が NULL でなければ流れではなく memory の位置へ書く。 */
typedef struct {
    FILE *stream;
    char *memory;
    int count;
} Sink;

static void put_one(Sink *sink, char c) {
    if (sink->memory != NULL) {
        *sink->memory = c;
        sink->memory++;
        if (sink->count >= 0) {
            sink->count++;
        }
    } else if (put_char((unsigned char)c, sink->stream) == EOF) {
        sink->count = -1;
    } else if (sink->count >= 0) {
        sink->count++;
    }
}

static void put_many(Sink *sink, char c, int n) {
    while (n-- > 0 && sink->count >= 0) {
        put_one(sink, c);
    }
}

static void put_text(Sink *sink, const char *text, int n) {
    while (n-- > 0 && sink->count >= 0) {
        put_one(sink, *text++);
    }
}

/* 64 ビットの値を基数 (8・10・16) で割り、余りを返す (64 ビットの割り算の助けを使わない)。 */
static unsigned int divide(unsigned long long *value, unsigned int radix) {
    unsigned int high = (unsigned int)(*value >> 32);
    unsigned int low = (unsigned int)*value;
    unsigned int parts[4];
    unsigned int rest = 0;
    int i;
    /* 上位が空なら i686 の除算一回で商と余りを得る。 */
    if (high == 0) {
        *value = low / radix;
        return low % radix;
    }
    parts[0] = high >> 16;
    parts[1] = high & 0xFFFFu;
    parts[2] = low >> 16;
    parts[3] = low & 0xFFFFu;
    for (i = 0; i < 4; i++) {
        unsigned int now = (rest << 16) | parts[i];
        parts[i] = now / radix;
        rest = now % radix;
    }
    *value = ((unsigned long long)((parts[0] << 16) | parts[1]) << 32) | ((parts[2] << 16) | parts[3]);
    return rest;
}

#define OUTPUT_OK 0
#define OUTPUT_PRECISION 1
#define OUTPUT_WIDE 2

/* 浮動小数点数の精度の上限 (msvcrt の MAXPRECISION) と、f の最も長い文字 (整数の 309 桁、小数点、
 * 精度、符号) が収まる大きさ。 */
#define MAX_PRECISION 512
#define FLOAT_BUFFER 900

/* format を書き出す。書いた文字の数か -1。扱わない変換に出会ったら *stop にその種類を置いて止まる。 */
static int output(FILE *stream, char *memory, const char *format, va_list args, int *stop) {
    Sink sink;
    char c;
    sink.stream = stream;
    sink.memory = memory;
    sink.count = 0;
    *stop = OUTPUT_OK;
    while ((c = *format++) != 0 && sink.count >= 0) {
        int flags = 0;
        int width = 0;
        int precision = -1;
        char buffer[32];
        char float_buffer[FLOAT_BUFFER];
        char prefix[2];
        int prefix_len = 0;
        const char *text = buffer;
        int text_len = 0;
        unsigned int radix = 10;
        int hex_add = 0;
        if (c != '%') {
            put_one(&sink, c);
            continue;
        }
        for (;;) {
            c = *format;
            if (c == '-') {
                flags |= FL_LEFT;
            } else if (c == '+') {
                flags |= FL_SIGN;
            } else if (c == ' ') {
                flags |= FL_SIGNSP;
            } else if (c == '#') {
                flags |= FL_ALTERNATE;
            } else if (c == '0') {
                flags |= FL_LEADZERO;
            } else {
                break;
            }
            format++;
        }
        if (*format == '*') {
            format++;
            width = va_arg(args, int);
            if (width < 0) {
                flags |= FL_LEFT;
                width = -width;
            }
        } else {
            while (*format >= '0' && *format <= '9') {
                width = width * 10 + (*format++ - '0');
            }
        }
        if (*format == '.') {
            format++;
            precision = 0;
            if (*format == '*') {
                format++;
                precision = va_arg(args, int);
                if (precision < 0) {
                    precision = -1;
                }
            } else {
                while (*format >= '0' && *format <= '9') {
                    precision = precision * 10 + (*format++ - '0');
                }
            }
        }
        for (;;) {
            c = *format;
            if (c == 'l' && format[1] == 'l') {
                flags |= FL_I64;
                format++;
            } else if (c == 'l') {
                flags |= FL_LONG;
            } else if (c == 'h') {
                flags |= FL_SHORT;
            } else if (c == 'L') {
                /* L は大きさの文字として読み、何も変えない。 */
            } else if (c == 'I') {
                if (format[1] == '6' && format[2] == '4') {
                    flags |= FL_I64;
                    format += 2;
                } else if (format[1] == '3' && format[2] == '2') {
                    flags &= ~FL_I64;
                    format += 2;
                } else if (format[1] != 'd' && format[1] != 'i' && format[1] != 'o' && format[1] != 'u' &&
                           format[1] != 'x' && format[1] != 'X') {
                    break;
                }
            } else if (c == 'w') {
                *stop = OUTPUT_WIDE;
                return sink.count;
            } else {
                break;
            }
            format++;
        }
        c = *format;
        if (c == 0) {
            break;
        }
        format++;
        switch (c) {
        case 'c':
            if ((flags & FL_LONG) != 0) {
                *stop = OUTPUT_WIDE;
                return sink.count;
            }
            buffer[0] = (char)va_arg(args, int);
            text_len = 1;
            break;
        case 'C':
        case 'S':
            *stop = OUTPUT_WIDE;
            return sink.count;
        case 's': {
            const char *p = va_arg(args, const char *);
            int limit = precision == -1 ? 0x7FFFFFFF : precision;
            if ((flags & FL_LONG) != 0) {
                *stop = OUTPUT_WIDE;
                return sink.count;
            }
            if (p == NULL) {
                p = "(null)";
            }
            text = p;
            while (limit-- > 0 && *p != 0) {
                p++;
                text_len++;
            }
            break;
        }
        case 'n':
            /* Windows の msvcrt は %n を受け付けない: 何も書き込まず、そこで書き出しをやめて -1 を返す。 */
            set_errno(EINVAL);
            return -1;
        case 'e':
        case 'E':
        case 'f':
        case 'g':
        case 'G': {
            double value = va_arg(args, double);
            if (precision < 0) {
                precision = 6;
            } else if (precision > MAX_PRECISION) {
                *stop = OUTPUT_PRECISION;
                return sink.count;
            }
            format_float(float_buffer, c, precision, (flags & FL_ALTERNATE) != 0, value);
            text = float_buffer;
            flags |= FL_SIGNED;
            if (*text == '-') {
                flags |= FL_NEGATIVE;
                text++;
            }
            text_len = (int)strlen(text);
            break;
        }
        case 'd':
        case 'i':
        case 'u':
        case 'o':
        case 'x':
        case 'X':
        case 'p': {
            unsigned long long number;
            char *end = buffer + sizeof(buffer) - 1;
            char *at = end;
            if (c == 'd' || c == 'i') {
                flags |= FL_SIGNED;
            } else if (c == 'o') {
                radix = 8;
                if ((flags & FL_ALTERNATE) != 0) {
                    flags |= FL_FORCEOCTAL;
                }
            } else if (c != 'u') {
                radix = 16;
                hex_add = c == 'x' ? 'a' - '9' - 1 : 'A' - '9' - 1;
                if (c == 'p') {
                    precision = 8;
                }
                if ((flags & FL_ALTERNATE) != 0) {
                    prefix[0] = '0';
                    prefix[1] = c == 'x' ? 'x' : 'X';
                    prefix_len = 2;
                }
            }
            if ((flags & FL_I64) != 0) {
                number = va_arg(args, unsigned long long);
            } else if ((flags & FL_SHORT) != 0) {
                int value = va_arg(args, int);
                number = (flags & FL_SIGNED) != 0 ? (unsigned long long)(long long)(short)value
                                                  : (unsigned long long)(unsigned short)value;
            } else {
                int value = va_arg(args, int);
                number = (flags & FL_SIGNED) != 0 ? (unsigned long long)(long long)value
                                                  : (unsigned long long)(unsigned int)value;
            }
            if ((flags & FL_SIGNED) != 0 && (long long)number < 0) {
                number = 0 - number;
                flags |= FL_NEGATIVE;
            }
            if (precision < 0) {
                precision = 1;
            } else {
                flags &= ~FL_LEADZERO;
            }
            if (number == 0) {
                prefix_len = 0;
            }
            while ((precision-- > 0 || number != 0) && at > buffer) {
                int digit = (int)divide(&number, radix) + '0';
                if (digit > '9') {
                    digit += hex_add;
                }
                *at-- = (char)digit;
            }
            text_len = (int)(end - at);
            text = at + 1;
            if ((flags & FL_FORCEOCTAL) != 0 && (text_len == 0 || *text != '0')) {
                *at = '0';
                text = at;
                text_len++;
            }
            break;
        }
        default:
            /* % と知らない変換の文字は、幅と印を使わずにその文字だけを書く。 */
            put_one(&sink, c);
            continue;
        }
        if ((flags & FL_SIGNED) != 0) {
            if ((flags & FL_NEGATIVE) != 0) {
                prefix[0] = '-';
                prefix_len = 1;
            } else if ((flags & FL_SIGN) != 0) {
                prefix[0] = '+';
                prefix_len = 1;
            } else if ((flags & FL_SIGNSP) != 0) {
                prefix[0] = ' ';
                prefix_len = 1;
            }
        }
        {
            int padding = width - text_len - prefix_len;
            if ((flags & (FL_LEFT | FL_LEADZERO)) == 0) {
                put_many(&sink, ' ', padding);
            }
            put_text(&sink, prefix, prefix_len);
            if ((flags & FL_LEADZERO) != 0 && (flags & FL_LEFT) == 0) {
                put_many(&sink, '0', padding);
            }
            put_text(&sink, text, text_len);
            if ((flags & FL_LEFT) != 0) {
                put_many(&sink, ' ', padding);
            }
        }
    }
    return sink.count;
}

static int print_stream(FILE *stream, const char *format, va_list args, int *stop) {
    int result;
    int lent;
    lock_stream(stream);
    lent = lend_buffer(stream);
    /* 文字一つのときは変換用の作業領域が不要。ロックと緩衝の扱いは共通。 */
    if (format[0] == '%' && format[1] == 'c' && format[2] == 0) {
        *stop = OUTPUT_OK;
        result = put_char((unsigned char)va_arg(args, int), stream) == EOF ? -1 : 1;
    } else {
        result = output(stream, NULL, format, args, stop);
    }
    return_buffer(lent, stream);
    unlock_stream(stream);
    return result;
}

int vfprintf(FILE *stream, const char *format, va_list args) {
    int stop;
    int result = print_stream(stream, format, args, &stop);
    if (stop == OUTPUT_PRECISION) {
        CrtUnsupported("vfprintf", "512 を超える浮動小数点数の精度");
    } else if (stop == OUTPUT_WIDE) {
        CrtUnsupported("vfprintf", "広い文字の変換 (C・S・lc・ls・w)");
    }
    return result;
}

int printf(const char *format, ...) {
    va_list args;
    int result;
    va_start(args, format);
    result = vfprintf(&_iob[1], format, args);
    va_end(args);
    return result;
}

int fprintf(FILE *stream, const char *format, ...) {
    va_list args;
    int result;
    int stop;
    va_start(args, format);
    result = print_stream(stream, format, args, &stop);
    va_end(args);
    if (stop == OUTPUT_PRECISION) {
        CrtUnsupported("fprintf", "512 を超える浮動小数点数の精度");
    } else if (stop == OUTPUT_WIDE) {
        CrtUnsupported("fprintf", "広い文字の変換 (C・S・lc・ls・w)");
    }
    return result;
}

int vsprintf(char *buffer, const char *format, va_list args) {
    int stop;
    int result = output(NULL, buffer, format, args, &stop);
    if (result >= 0) {
        buffer[result] = 0;
    }
    if (stop == OUTPUT_PRECISION) {
        CrtUnsupported("vsprintf", "512 を超える浮動小数点数の精度");
    } else if (stop == OUTPUT_WIDE) {
        CrtUnsupported("vsprintf", "広い文字の変換 (C・S・lc・ls・w)");
    }
    return result;
}

int sprintf(char *buffer, const char *format, ...) {
    va_list args;
    int result;
    va_start(args, format);
    result = vsprintf(buffer, format, args);
    va_end(args);
    return result;
}
