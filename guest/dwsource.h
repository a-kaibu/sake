/* 文字列を渡す側 (IDWriteTextAnalysisSource) と、書体の代わりを探す (IDWriteFontFallback::MapCharacters) 呼び出し。 */
#ifndef SAKE_GUEST_DWSOURCE_H
#define SAKE_GUEST_DWSOURCE_H

#include "dwfonts.h"

typedef HRESULT(WINAPI *MAPFN)(void *self, void *source, DWORD start, DWORD length, void *collection, const WCHAR *family, DWORD weight, DWORD style, DWORD stretch, DWORD *mapped, void **font, DWORD *scale);

static const WCHAR *source_text;
static DWORD source_length;
static const WCHAR *source_locale;
static BOOL source_shown;
/* 0 でなければ、一度に渡す文字列の最大の長さ。 */
static DWORD source_chunk;
/* 文字列と地域の答え。 */
static HRESULT source_failing, locale_failing;
/* 文字列の答えが失敗し始める位置と、地域の答える長さの上限と、尋ねられた IID を全て書くか。 */
static DWORD source_fails_from, locale_most = 0xFFFFFFFFu;
static BOOL source_whole_iid;
/* GetParagraphReadingDirection の答え。 */
static DWORD source_reading;
/* GetParagraphReadingDirection の答え。 */
static DWORD source_reading;

static HRESULT WINAPI source_query(void *self, const GUID *iid, void **got) {
    (void)self;
    if (source_shown) {
        add("  source query ");
        add_hex(iid->a, 8);
        if (source_whole_iid) {
            const DWORD *words = (const DWORD *)iid;
            DWORD i;
            for (i = 1; i < 4; i++) {
                add(" ");
                add_hex(words[i], 8);
            }
        }
        flush();
    }
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI source_count(void *self) {
    (void)self;
    if (source_shown) {
        add("  source reference");
        flush();
    }
    return 1;
}
static void source_asked(const char *name, DWORD position) {
    if (source_shown) {
        add("  source ");
        add(name);
        add_field(" ", position);
        flush();
    }
}
static HRESULT WINAPI source_at(void *self, DWORD position, const WCHAR **text_at, DWORD *length) {
    (void)self;
    source_asked("text", position);
    *text_at = position < source_length ? source_text + position : NULL;
    *length = position < source_length ? source_length - position : 0;
    if (source_chunk != 0 && *length > source_chunk) {
        *length = source_chunk;
    }
    return position >= source_fails_from ? source_failing : 0;
}
static HRESULT WINAPI source_before(void *self, DWORD position, const WCHAR **text_before, DWORD *length) {
    (void)self;
    source_asked("before", position);
    *text_before = position > 0 && position <= source_length ? source_text : NULL;
    *length = position > 0 && position <= source_length ? position : 0;
    return 0;
}
static DWORD WINAPI source_direction(void *self) {
    (void)self;
    source_asked("direction", 0);
    return source_reading;
}
static HRESULT WINAPI source_named(void *self, DWORD position, DWORD *length, const WCHAR **locale) {
    (void)self;
    source_asked("locale", position);
    *length = source_length - position < locale_most ? source_length - position : locale_most;
    *locale = source_locale;
    return locale_failing;
}
static HRESULT WINAPI source_numbers(void *self, DWORD position, DWORD *length, void **substitution) {
    (void)self;
    source_asked("numbers", position);
    *length = source_length - position;
    *substitution = NULL;
    return 0;
}
static const void *const SOURCE_METHODS[] = {(const void *)source_query, (const void *)source_count, (const void *)source_count, (const void *)source_at, (const void *)source_before, (const void *)source_direction, (const void *)source_named, (const void *)source_numbers};
static const void *const *source = SOURCE_METHODS;

/* 書体の家族の名前と、太さ・幅・傾き・模倣。 */
static inline void add_font(void *font) {
    void *family = NULL, *names = NULL;
    if (font == NULL) {
        add("none");
        return;
    }
    SLOT(font, 3, OUTFN)(font, &family);
    SLOT(family, 6, OUTFN)(family, &names);
    text[0] = 0;
    SLOT(names, 8, TEXTFN)(names, 0, text, COUNT(text));
    add("\"");
    add_wide(text);
    add("\"");
    release(names);
    release(family);
    add("/");
    add_number(SLOT(font, 4, GETFN)(font));
    add("/");
    add_number(SLOT(font, 5, GETFN)(font));
    add("/");
    add_number(SLOT(font, 6, GETFN)(font));
    add("/");
    add_number(SLOT(font, 10, GETFN)(font));
}

#endif
