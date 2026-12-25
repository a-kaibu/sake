#include "internal.h"

/* ---- "C" のロケールの照合と変形 (strcoll・wcscoll・strxfrm・wcsxfrm と _l) ------------------------------- */

/* 照合は単位の値の順 (-1・0・1)。どちらかが NULL なら引数の誤りで INT_MAX。 */
#define COLLATE(name, unit, widen)                                                                                     \
    int name(const unit *a, const unit *b) {                                                                           \
        if (a == NULL || b == NULL) {                                                                                  \
            invalid_parameter();                                                                                       \
            return (int)INT_MAX;                                                                                       \
        }                                                                                                              \
        while (*a != 0 && *a == *b) {                                                                                  \
            a++;                                                                                                       \
            b++;                                                                                                       \
        }                                                                                                              \
        return (widen)*a < (widen)*b ? -1 : (widen)*a > (widen)*b;                                                     \
    }

COLLATE(strcoll, char, unsigned char)
COLLATE(wcscoll, WCHAR, WCHAR)

/*
 * 変形は写し: 大きさまで写して、余りは 0 で埋め (終端の余りが無ければ置かない)、元の長さを返す。大きさ 0 なら写さない。
 * 元が NULL、入れ物が NULL で大きさがある、大きさが INT_MAX を超える、は引数の誤りで INT_MAX。
 */
#define TRANSFORM(name, unit, length)                                                                                  \
    size_t name(unit *to, const unit *from, size_t size) {                                                             \
        size_t count;                                                                                                  \
        size_t at;                                                                                                     \
        if (from == NULL || (to == NULL && size != 0) || size > INT_MAX) {                                             \
            invalid_parameter();                                                                                       \
            return INT_MAX;                                                                                            \
        }                                                                                                              \
        count = length(from);                                                                                          \
        for (at = 0; at < size; at++) {                                                                                \
            to[at] = at < count ? from[at] : 0;                                                                        \
        }                                                                                                              \
        return count;                                                                                                  \
    }

TRANSFORM(strxfrm, char, strlen)
TRANSFORM(wcsxfrm, WCHAR, wcslen)

int _wcscoll_l(const WCHAR *a, const WCHAR *b, const void *locale) {
    c_locale_only("_wcscoll_l", locale);
    return wcscoll(a, b);
}

size_t _wcsxfrm_l(WCHAR *to, const WCHAR *from, size_t size, const void *locale) {
    c_locale_only("_wcsxfrm_l", locale);
    return wcsxfrm(to, from, size);
}
