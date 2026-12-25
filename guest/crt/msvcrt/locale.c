#include "internal.h"

/* ---- "C" のロケール (setlocale・localeconv)、エラーの文 (strerror)、広い文字の列 (wcslen) ------- */

/* msvcrt の分類は LC_ALL (0) から LC_TIME (5) まで。どの分類も "C" のまま変わらない。 */
#define LC_MAX 5

char *setlocale(int category, const char *locale) {
    static char c_locale[] = "C";
    if (category < 0 || category > LC_MAX) {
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

/* 文をスレッドごとの一つの緩衝に写して返す (次の呼び出しが同じ緩衝に書く)。 */
char *strerror(int number) {
    char *message = thread_data()->message;
    int index = number < 0 || number >= ERROR_TEXTS - 1 ? ERROR_TEXTS - 1 : number;
    strcpy(message, error_texts[index]);
    return message;
}

size_t wcslen(const unsigned short *text) {
    const unsigned short *end = text;
    while (*end != 0) {
        end++;
    }
    return (size_t)(end - text);
}
