#include "internal.h"

/* ---- 字の判定 (__iscsym・iswascii)、"C" のロケールの照合 (_stricoll など)、_wtof、_s の順に探す関数 ---------- */

int __toascii(int c) {
    return c & 0x7F;
}

int iswascii(WCHAR unit) {
    return unit < 0x80;
}

/* C の識別子の先頭に使える字。 */
int __iscsymf(int c) {
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '_';
}

int __iscsym(int c) {
    return __iscsymf(c) || (c >= '0' && c <= '9');
}

/* "C" のロケールの照合は、文字の値の順。NULL (と数が大きすぎること) は引数の誤りで _NLSCMPERROR。 */
#define COLLATED(name, unit, compare)                                                                                  \
    int name(const unit *a, const unit *b) {                                                                           \
        if (a == NULL || b == NULL) {                                                                                  \
            invalid_parameter();                                                                                       \
            return (int)INT_MAX;                                                                                       \
        }                                                                                                              \
        return compare(a, b);                                                                                          \
    }

#define COUNTED_COLLATED(name, unit, compare)                                                                          \
    int name(const unit *a, const unit *b, size_t count) {                                                             \
        if (count == 0) {                                                                                              \
            return 0;                                                                                                  \
        }                                                                                                              \
        if (a == NULL || b == NULL || count > INT_MAX) {                                                               \
            invalid_parameter();                                                                                       \
            return (int)INT_MAX;                                                                                       \
        }                                                                                                              \
        return compare(a, b, count);                                                                                   \
    }

COLLATED(_stricoll, char, _stricmp)
COLLATED(_wcsicoll, WCHAR, _wcsicmp)
COUNTED_COLLATED(_strncoll, char, strncmp)
COUNTED_COLLATED(_wcsncoll, WCHAR, wcsncmp)
COUNTED_COLLATED(_strnicoll, char, _strnicmp)
COUNTED_COLLATED(_wcsnicoll, WCHAR, _wcsnicmp)

double atof(const char *text);

/* 先頭の空白の後の ASCII の続きを、atof と同じに読む。 */
double _wtof(const WCHAR *text) {
    size_t length = 0;
    size_t at;
    char *narrow;
    double value;
    if (text == NULL) {
        invalid_parameter();
        return 0.0;
    }
    while (iswspace(*text)) {
        text++;
    }
    while (text[length] != 0 && text[length] < 0x80) {
        length++;
    }
    narrow = (char *)malloc(length + 1);
    if (narrow == NULL) {
        return 0.0;
    }
    for (at = 0; at < length; at++) {
        narrow[at] = (char)text[at];
    }
    narrow[length] = 0;
    value = atof(narrow);
    free(narrow);
    return value;
}

typedef int(__cdecl *ContextCompare)(void *, const void *, const void *);

void *_lfind_s(const void *key, const void *base, unsigned int *count, size_t width, ContextCompare compare, void *context) {
    unsigned int index;
    if (key == NULL || count == NULL || (base == NULL && *count != 0) || width == 0 || compare == NULL) {
        refuse(EINVAL);
        return NULL;
    }
    for (index = 0; index < *count; index++) {
        const char *element = (const char *)base + (size_t)index * width;
        if (compare(context, key, element) == 0) {
            return (void *)element;
        }
    }
    return NULL;
}

void *_lsearch_s(const void *key, void *base, unsigned int *count, size_t width, ContextCompare compare, void *context) {
    void *found;
    char *end;
    if (key == NULL || count == NULL || base == NULL || width == 0 || compare == NULL) {
        refuse(EINVAL);
        return NULL;
    }
    found = _lfind_s(key, base, count, width, compare, context);
    if (found != NULL) {
        return found;
    }
    end = (char *)base + (size_t)*count * width;
    memcpy(end, key, width);
    *count += 1u;
    return end;
}
