#include "internal.h"

/* ---- "C" のロケールの多バイトと 16 ビットの文字の変換 (mbtowc・mbstowcs・wctomb・wcstombs と _l) ------------ */

/* "C" のロケールでは、バイトの値がそのまま単位の値になる。255 を超える単位はバイトにできない (EILSEQ)。 */

int mbtowc(WCHAR *to, const char *from, size_t size) {
    if (from == NULL || size == 0) {
        return 0;
    }
    if (to != NULL) {
        *to = (unsigned char)*from;
    }
    return *from != 0;
}

int wctomb(char *to, WCHAR unit) {
    if (to == NULL) {
        return 0;
    }
    if (unit > 0xFF) {
        *to = 0;
        set_errno(EILSEQ);
        return -1;
    }
    *to = (char)unit;
    return 1;
}

size_t mbstowcs(WCHAR *to, const char *from, size_t size) {
    size_t at;
    if (to != NULL && size == 0) {
        return 0;
    }
    if (to != NULL) {
        to[0] = 0;
    }
    if (from == NULL || (to != NULL && size > INT_MAX)) {
        invalid_parameter();
        return (size_t)-1;
    }
    if (to == NULL) {
        return strlen(from);
    }
    for (at = 0; at < size; at++) {
        to[at] = (unsigned char)from[at];
        if (from[at] == 0) {
            break;
        }
    }
    return at;
}

/* 数えるだけ (to が NULL) なら、単位の値を見ない。 */
size_t wcstombs(char *to, const WCHAR *from, size_t size) {
    size_t at;
    if (to != NULL && size == 0) {
        return 0;
    }
    if (from == NULL || (to != NULL && size > INT_MAX)) {
        invalid_parameter();
        return (size_t)-1;
    }
    if (to == NULL) {
        return wcslen(from);
    }
    for (at = 0; at < size; at++) {
        if (from[at] > 0xFF) {
            set_errno(EILSEQ);
            return (size_t)-1;
        }
        to[at] = (char)from[at];
        if (from[at] == 0) {
            break;
        }
    }
    return at;
}

/* sake のロケールは "C" だけで、_create_locale は無いので、NULL でないロケールは作れない。 */
static void c_locale_only(const char *function, const void *locale) {
    if (locale != NULL) {
        CrtUnsupported(function, "NULL でないロケール");
    }
}

size_t _mbstowcs_l(WCHAR *to, const char *from, size_t size, const void *locale) {
    c_locale_only("_mbstowcs_l", locale);
    return mbstowcs(to, from, size);
}

size_t _wcstombs_l(char *to, const WCHAR *from, size_t size, const void *locale) {
    c_locale_only("_wcstombs_l", locale);
    return wcstombs(to, from, size);
}
