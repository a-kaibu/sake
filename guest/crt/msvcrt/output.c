#include "internal.h"

/* ---- 書式つきの書き出し ---------------------------------------------------------------------- */

/* 狭い字を流れへ書く。 */
#define SEND_BYTE(sink, c) (put_char((unsigned char)(c), (sink)->stream) != EOF)
/* 広い字の書き出し先は入れ物だけ。 */
#define SEND_UNIT(sink, c) ((void)(c), 0)
/* "C" のロケールの狭い字と広い字は、0 から 255 が同じ値。 */
#define BYTE_OF(unit) ((unit) > 0xFF ? -1 : (int)(unit))
#define UNIT_OF(byte) ((unsigned char)(byte))
#define SAME(c) (c)

#include "bytes.h"
#define SEND SEND_BYTE
#define NARROWED BYTE_OF
#define WIDENED SAME
#define FULL_ERROR ERANGE
#include "print.h"
#undef SEND
#undef NARROWED
#undef WIDENED
#undef FULL_ERROR
#include "unnamed.h"

#include "units.h"
#define SEND SEND_UNIT
#define NARROWED SAME
#define WIDENED UNIT_OF
#define FULL_ERROR 0
#include "print.h"
#undef SEND
#undef NARROWED
#undef WIDENED
#undef FULL_ERROR
#include "unnamed.h"

/* 大きさを受け取らない広い字の二つの名前。 */
int swprintf(WCHAR *text, const WCHAR *format, ...) {
    va_list args;
    int result;
    va_start(args, format);
    result = vswprintf(text, format, args);
    va_end(args);
    return result;
}

/* ---- 流れへの書き出し (printf・fprintf・vfprintf) ------------------------------------------- */

int vfprintf(FILE *stream, const char *format, va_list args) {
    int result;
    int lent;
    if (stream == NULL || format == NULL) {
        invalid_parameter();
        return -1;
    }
    lock_stream(stream);
    lent = lend_buffer(stream);
    /* 文字一つのときは変換用の作業領域が不要。ロックと緩衝の扱いは共通。 */
    if (format[0] == '%' && format[1] == 'c' && format[2] == 0) {
        result = put_char((unsigned char)va_arg(args, int), stream) == EOF ? -1 : 1;
    } else {
        ByteSink sink = {stream, NULL, 0, 0, 0};
        result = output_bytes(&sink, format, args, 0);
    }
    return_buffer(lent, stream);
    unlock_stream(stream);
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
    va_start(args, format);
    result = vfprintf(stream, format, args);
    va_end(args);
    return result;
}
