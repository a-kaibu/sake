#include "internal.h"

/* ---- "C" のロケール (setlocale・localeconv)、エラーの文 (strerror) ------- */

/* msvcrt の分類は LC_ALL (0) から LC_TIME (5) まで。どの分類も "C" のまま変わらない。 */
#define LC_MAX 5

char *setlocale(int category, const char *locale) {
    static char c_locale[] = "C";
    if (category < 0 || category > LC_MAX) {
        invalid_parameter();
        return NULL;
    }
    if (locale != NULL && strcmp(locale, "C") != 0) {
        CrtUnsupported("setlocale", "C のロケール以外");
    }
    return c_locale;
}

/* "C" のロケールの数の書き方: 小数点は "."、他の列は空、数は CHAR_MAX (127)。 */
typedef struct {
    char *decimal_point;
    char *thousands_sep;
    char *grouping;
    char *int_curr_symbol;
    char *currency_symbol;
    char *mon_decimal_point;
    char *mon_thousands_sep;
    char *mon_grouping;
    char *positive_sign;
    char *negative_sign;
    char int_frac_digits;
    char frac_digits;
    char p_cs_precedes;
    char p_sep_by_space;
    char n_cs_precedes;
    char n_sep_by_space;
    char p_sign_posn;
    char n_sign_posn;
} Conventions;

static char point[] = ".";
static char nothing[] = "";
static Conventions c_conventions = {point, nothing, nothing, nothing, nothing, nothing, nothing, nothing, nothing,
                                    nothing, 127, 127, 127, 127, 127, 127, 127, 127};

Conventions *localeconv(void) {
    return &c_conventions;
}

/* char が符号なしの実行ファイルの起動の部品が呼ぶ: "C" のロケールの「無い」を表す数を UCHAR_MAX にする。 */
int __lconv_init(void) {
    static const Conventions unsigned_char = {point, nothing, nothing, nothing, nothing, nothing, nothing, nothing, nothing,
                                              nothing, (char)255, (char)255, (char)255, (char)255, (char)255, (char)255,
                                              (char)255, (char)255};
    c_conventions = unsigned_char;
    return 0;
}

/* msvcrt の _sys_errlist: 番号 0 から 42 の文と、範囲の外の番号の "Unknown error"。 */
static const char *const error_texts[] = {
    "No error", "Operation not permitted", "No such file or directory", "No such process",
    "Interrupted function call", "Input/output error", "No such device or address", "Arg list too long",
    "Exec format error", "Bad file descriptor", "No child processes", "Resource temporarily unavailable",
    "Not enough space", "Permission denied", "Bad address", "Unknown error", "Resource device", "File exists",
    "Improper link", "No such device", "Not a directory", "Is a directory", "Invalid argument",
    "Too many open files in system", "Too many open files", "Inappropriate I/O control operation",
    "Unknown error", "File too large", "No space left on device", "Invalid seek", "Read-only file system",
    "Too many links", "Broken pipe", "Domain error", "Result too large", "Unknown error",
    "Resource deadlock avoided", "Unknown error", "Filename too long", "No locks available",
    "Function not implemented", "Directory not empty", "Illegal byte sequence", "Unknown error"};

#define ERROR_TEXTS ((int)(sizeof(error_texts) / sizeof(error_texts[0])))

static const char *error_text(int number) {
    return error_texts[number < 0 || number >= ERROR_TEXTS - 1 ? ERROR_TEXTS - 1 : number];
}

/* 文をスレッドごとの一つの緩衝に写して返す (次の呼び出しが同じ緩衝に書く)。緩衝を取れなければ決まった文を返す。 */
char *strerror(int number) {
    ThreadData *data = thread_data();
    if (data->message == NULL && (data->message = (char *)malloc(MESSAGE_ROOM)) == NULL) {
        static char no_memory[] = "Visual C++ CRT: Not enough memory to complete call to strerror.";
        return no_memory;
    }
    return strcpy(data->message, error_text(number));
}

/* 狭い字の文 (ASCII) を、size 単位の text に入るだけ写す。 */
static void widen_text(WCHAR *text, size_t size, const char *from) {
    size_t at;
    for (at = 0; at + 1 < size && from[at] != 0; at++) {
        text[at] = (unsigned char)from[at];
    }
    text[at] = 0;
}

WCHAR *_wcserror(int number) {
    ThreadData *data = thread_data();
    if (data->wide_message == NULL && (data->wide_message = (WCHAR *)malloc(MESSAGE_ROOM * sizeof(WCHAR))) == NULL) {
        return NULL;
    }
    widen_text(data->wide_message, MESSAGE_ROOM, error_text(number));
    return data->wide_message;
}

/* 入りきらない文は入るだけを残し、誤りとしない。 */
int strerror_s(char *text, size_t size, int number) {
    if (text == NULL || size == 0) {
        invalid_parameter();
        return EINVAL;
    }
    return strncpy_s(text, size, error_text(number), size - 1);
}

int _wcserror_s(WCHAR *text, size_t size, int number) {
    if (text == NULL || size == 0) {
        invalid_parameter();
        return EINVAL;
    }
    widen_text(text, size, error_text(number));
    return 0;
}
