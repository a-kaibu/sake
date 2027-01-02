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

/* "C" のロケールの照合は、文字の値の順。NULL (と数が大きすぎること) は引数の誤りで _NLSCMPERROR。
 *
 * 戻り値の形は実機に合わせる。32 ビットは、_stricoll・_strnicoll が -1・0・1 で、他は値の差。64 ビットは、_strncoll が
 * -1・0・1 で、他は値の差。_wcsnicoll は count が 0 なら数を区切らずに比べる (実機の "C" の経路は、数を減らしてから
 * 0 かを見る)。 */
#ifdef _WIN64
#define BYTES_FOLDED_ARE_APART 1
#define BYTES_COUNTED_ARE_APART 0
#else
#define BYTES_FOLDED_ARE_APART 0
#define BYTES_COUNTED_ARE_APART 1
#endif

static int signed_only(int difference) {
    return (difference > 0) - (difference < 0);
}

/* 大文字と小文字を区別しない、値の差 (多くても count 文字)。 */
static int folded_apart(const char *a, const char *b, size_t count) {
    int x = 0;
    int y = 0;
    for (; count != 0; count--) {
        x = tolower((unsigned char)*a++);
        y = tolower((unsigned char)*b++);
        if (x == 0 || x != y) {
            break;
        }
    }
    return x - y;
}

#define REFUSED_COMPARE(a, b, count)                                                                                   \
    if ((a) == NULL || (b) == NULL || (count) > INT_MAX) {                                                             \
        invalid_parameter();                                                                                           \
        return (int)INT_MAX;                                                                                           \
    }

int _stricoll(const char *a, const char *b) {
    int apart;
    REFUSED_COMPARE(a, b, 0u)
    apart = folded_apart(a, b, (size_t)-1);
    return BYTES_FOLDED_ARE_APART ? apart : signed_only(apart);
}

int _strnicoll(const char *a, const char *b, size_t count) {
    int apart;
    if (count == 0) {
        return 0;
    }
    REFUSED_COMPARE(a, b, count)
    apart = folded_apart(a, b, count);
    return BYTES_FOLDED_ARE_APART ? apart : signed_only(apart);
}

int _strncoll(const char *a, const char *b, size_t count) {
    int apart;
    if (count == 0) {
        return 0;
    }
    REFUSED_COMPARE(a, b, count)
    apart = strncmp(a, b, count);
    return BYTES_COUNTED_ARE_APART ? apart : signed_only(apart);
}

int _wcsicoll(const WCHAR *a, const WCHAR *b) {
    REFUSED_COMPARE(a, b, 0u)
    return _wcsicmp(a, b);
}

int _wcsncoll(const WCHAR *a, const WCHAR *b, size_t count) {
    if (count == 0) {
        return 0;
    }
    REFUSED_COMPARE(a, b, count)
    return wcsncmp(a, b, count);
}

int _wcsnicoll(const WCHAR *a, const WCHAR *b, size_t count) {
    REFUSED_COMPARE(a, b, count)
    return _wcsnicmp(a, b, count == 0 ? (size_t)-1 : count);
}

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
