#include "internal.h"

/* ---- メモリと文字列 ------------------------------------------------------------------------ */

void *memcpy(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    while (n-- != 0) {
        *d++ = *s++;
    }
    return to;
}

void *memmove(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    if (d <= s || d >= s + n) {
        while (n-- != 0) {
            *d++ = *s++;
        }
    } else {
        d += n;
        s += n;
        while (n-- != 0) {
            *--d = *--s;
        }
    }
    return to;
}

void *memset(void *to, int value, size_t n) {
    unsigned char *d = (unsigned char *)to;
    while (n-- != 0) {
        *d++ = (unsigned char)value;
    }
    return to;
}

int memcmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return *x < *y ? -1 : 1;
        }
    }
    return 0;
}

void *memchr(const void *p, int value, size_t n) {
    const unsigned char *s = (const unsigned char *)p;
    for (; n != 0; n--, s++) {
        if (*s == (unsigned char)value) {
            return (void *)s;
        }
    }
    return NULL;
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

int strcmp(const char *a, const char *b) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    while (*x != 0 && *x == *y) {
        x++;
        y++;
    }
    return *x == *y ? 0 : (*x < *y ? -1 : 1);
}

int strncmp(const char *a, const char *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return (int)*x - (int)*y;
        }
        if (*x == 0) {
            return 0;
        }
    }
    return 0;
}

char *strcpy(char *to, const char *from) {
    char *d = to;
    while ((*d++ = *from++) != 0) {
    }
    return to;
}

char *strncpy(char *to, const char *from, size_t n) {
    char *d = to;
    for (; n != 0 && *from != 0; n--) {
        *d++ = *from++;
    }
    for (; n != 0; n--) {
        *d++ = 0;
    }
    return to;
}

char *strcat(char *to, const char *from) {
    strcpy(to + strlen(to), from);
    return to;
}

char *strchr(const char *s, int c) {
    for (;; s++) {
        if (*s == (char)c) {
            return (char *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
}

char *strrchr(const char *s, int c) {
    const char *last = NULL;
    for (;; s++) {
        if (*s == (char)c) {
            last = s;
        }
        if (*s == 0) {
            return (char *)last;
        }
    }
}

char *strstr(const char *haystack, const char *needle) {
    size_t n = strlen(needle);
    if (n == 0) {
        return (char *)haystack;
    }
    for (; *haystack != 0; haystack++) {
        if (*haystack == *needle && strncmp(haystack, needle, n) == 0) {
            return (char *)haystack;
        }
    }
    return NULL;
}

char *_strdup(const char *s) {
    size_t n = strlen(s) + 1;
    char *copy = (char *)allocate(n);
    if (copy != NULL) {
        memcpy(copy, s, n);
    }
    return copy;
}

/* 区切りの集合に入るか。 */
static int in_delims(char c, const char *delims) {
    for (; *delims != 0; delims++) {
        if (*delims == c) {
            return 1;
        }
    }
    return 0;
}

/* Windows の msvcrt の strtok: 続きの位置はスレッドごとのデータに覚える。先頭の区切りを飛ばし、
 * 区切りか終端までを返す。区切りには終端を書いて続きをその次に覚える。列が無ければ NULL。 */
char *strtok(char *text, const char *delims) {
    ThreadData *data = thread_data();
    char *start = text != NULL ? text : data->token;
    char *end;
    if (start == NULL) {
        return NULL;
    }
    while (*start != 0 && in_delims(*start, delims)) {
        start++;
    }
    if (*start == 0) {
        data->token = start;
        return NULL;
    }
    end = start;
    while (*end != 0 && !in_delims(*end, delims)) {
        end++;
    }
    if (*end != 0) {
        *end = 0;
        end++;
    }
    data->token = end;
    return start;
}
