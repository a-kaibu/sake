/* DirectWrite の書体の集まりを調べるゲストの共通の部分。 */
#ifndef SAKE_GUEST_DWFONTS_H
#define SAKE_GUEST_DWFONTS_H

#include "dwrite.h"

typedef HRESULT(WINAPI *COLLECTIONFN)(void *self, void **collection, BOOL check);
typedef HRESULT(WINAPI *ATFN)(void *self, DWORD index, void **got);
typedef HRESULT(WINAPI *FINDFN)(void *self, const WCHAR *name, DWORD *index, BOOL *exists);
typedef HRESULT(WINAPI *MATCHFN)(void *self, DWORD weight, DWORD stretch, DWORD style, void **got);
typedef HRESULT(WINAPI *STRINGSFN)(void *self, DWORD id, void **strings, BOOL *exists);
typedef HRESULT(WINAPI *LENGTHFN)(void *self, DWORD index, DWORD *length);
typedef HRESULT(WINAPI *TEXTFN)(void *self, DWORD index, WCHAR *text, DWORD size);
typedef HRESULT(WINAPI *HASFN)(void *self, DWORD character, BOOL *exists);
typedef void(WINAPI *METRICSFN)(void *self, void *metrics);
typedef HRESULT(WINAPI *FILESFN)(void *self, DWORD *count, void **files);
typedef HRESULT(WINAPI *KEYFN)(void *self, const void **key, DWORD *size);
typedef HRESULT(WINAPI *FROMFACE)(void *self, void *face, void **font);
typedef HRESULT(WINAPI *PATHFN)(void *self, const void *key, DWORD size, WCHAR *path, DWORD length);

static const GUID IID_LOCAL_LOADER = {0xb2d9f3ec, 0xc9fe, 0x4a11, {0xa2, 0xec, 0xd8, 0x62, 0x08, 0xf7, 0xc0, 0xa2}};

static void *factory;
static void *collection;
static WCHAR text[2048];
static char row[8192];
static DWORD at;

static inline void add_char(char c) {
    if (at < sizeof row - 3) {
        row[at++] = c;
    }
}
static inline void add(const char *s) {
    while (*s != 0) {
        add_char(*s++);
    }
}
static inline void add_hex(DWORD value, int digits) {
    static const char HEX[] = "0123456789abcdef";
    while (digits > 0) {
        digits--;
        add_char(HEX[(value >> (4 * digits)) & 0xFu]);
    }
}
static inline void add_number(DWORD value) {
    char digits[10];
    int n = 0;
    do {
        digits[n++] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    while (n > 0) {
        add_char(digits[--n]);
    }
}
static inline void add_field(const char *name, DWORD value) {
    add(name);
    add_number(value);
}
/* ASCII でない単位と `\`・`"` は \uXXXX。 */
static inline void add_wide(const WCHAR *s) {
    for (; *s != 0; s++) {
        if (*s >= 0x20 && *s < 0x7F && *s != '"' && *s != '\\') {
            add_char((char)*s);
        } else {
            add("\\u");
            add_hex(*s, 4);
        }
    }
}
static inline void flush(void) {
    row[at++] = '\r';
    row[at++] = '\n';
    row[at] = 0;
    at = 0;
    put(row);
}

/* 地域ごとの文字列: ` 地域="文字列"`。 */
static inline void add_strings(void *strings) {
    DWORD count = SLOT(strings, 3, GETFN)(strings);
    DWORD i;
    for (i = 0; i < count; i++) {
        text[0] = 0;
        SLOT(strings, 6, TEXTFN)(strings, i, text, COUNT(text));
        add(" ");
        add_wide(text);
        text[0] = 0;
        SLOT(strings, 8, TEXTFN)(strings, i, text, COUNT(text));
        add("=\"");
        add_wide(text);
        add("\"");
    }
}

static inline void begin_fonts(const char *name) {
    put(name);
    put(": start\r\n");
    line("factory", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    line("collection", (DWORD)SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 0));
}

#endif
