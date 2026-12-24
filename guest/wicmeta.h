/* IWICMetadataQueryReader の中身を入れ子まで書く、ゲストの共通の手順。 */
#ifndef SAKE_GUEST_WICMETA_H
#define SAKE_GUEST_WICMETA_H

#include "wicfile.h"

typedef unsigned short WCHAR;
IMPORT void WINAPI CoTaskMemFree(void *block);

static const GUID IID_READER = {0x30989668, 0xe1c9, 0x4597, {0xb3, 0x95, 0x45, 0x8e, 0xed, 0xb8, 0x08, 0xdf}};
static const GUID IID_STRINGS = {0x00000101, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};

#define READER_CONTAINER 3
#define READER_LOCATION 4
#define READER_GET 5
#define READER_ENUM 6
#define ENUM_NEXT 3
#define ENUM_SKIP 4
#define ENUM_RESET 5
#define ENUM_CLONE 6

static void put_wide(const WCHAR *text) {
    char one[2] = {0, 0};
    for (; *text != 0; text++) {
        if (*text >= 0x20 && *text < 0x7f) {
            one[0] = (char)*text;
            put(one);
        } else {
            put("<");
            put_hex(*text);
            put(">");
        }
    }
}

static inline void widen(WCHAR *to, const char *from) {
    DWORD i;
    for (i = 0; from[i] != 0; i++) {
        to[i] = (WCHAR)(unsigned char)from[i];
    }
    to[i] = 0;
}

static void put_bytes(const unsigned char *data, DWORD count) {
    DWORD i;
    for (i = 0; i < count && i < 80; i++) {
        put_byte(data[i]);
    }
}

static void pad(DWORD depth) {
    DWORD i;
    for (i = 0; i <= depth; i++) {
        put("  ");
    }
}

static void walk(void *reader, DWORD depth);

/* PROPVARIANT (16 バイト: 種類・予約 3 語・値 8 バイト)。 */
static void value(const DWORD *variant, DWORD depth) {
    DWORD kind = variant[0] & 0xffffu;
    put(" vt=");
    put_hex(kind);
    put(" ");
    if (kind == 13) {
        void *object = (void *)variant[2], *reader = NULL;
        HRESULT hr = object == NULL ? -1 : QUERY(object, &IID_READER, &reader);
        put("reader=");
        put_hex((DWORD)hr);
        put("\r\n");
        if (hr == 0) {
            walk(reader, depth + 1);
            RELEASE(reader);
        }
        return;
    }
    if (kind == 30) {
        const char *text = (const char *)variant[2];
        put_bytes((const unsigned char *)text, length(text));
    } else if (kind == 31) {
        put_wide((const WCHAR *)variant[2]);
    } else if (kind == 65) {
        put_hex(variant[2]);
        put(" ");
        put_bytes((const unsigned char *)variant[3], variant[2]);
    } else if (kind == 0x1011 || kind == 0x1012 || kind == 0x1013) {
        put_hex(variant[2]);
        put(" ");
        put_bytes((const unsigned char *)variant[3], variant[2] << (kind - 0x1011));
    } else if (kind != 0) {
        put_hex(variant[3]);
        put(":");
        put_hex(variant[2]);
    }
    put("\r\n");
}

static HRESULT ask_name(void *reader, const WCHAR *name, DWORD depth) {
    DWORD variant[4] = {0, 0, 0, 0};
    HRESULT hr = CALL2(reader, READER_GET, name, variant);
    DWORD error = GetLastError();
    pad(depth);
    put_wide(name);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    if (hr == 0) {
        value(variant, depth);
    } else {
        put("\r\n");
    }
    SetLastError(MARK);
    return hr;
}

static void container_of(void *reader, DWORD depth) {
    GUID guid;
    WCHAR place[64];
    DWORD count = FILLED;
    HRESULT hr;
    fill(&guid, 0xcc, 16);
    fill(place, 0xcc, sizeof place);
    hr = CALL1(reader, READER_CONTAINER, &guid);
    pad(depth);
    put("container=");
    put_hex((DWORD)hr);
    put(" ");
    put_bytes((const unsigned char *)&guid, 16);
    hr = CALL3(reader, READER_LOCATION, 64, place, &count);
    put(" location=");
    put_hex((DWORD)hr);
    put(" ");
    put_hex(count);
    put(" ");
    put_wide(place);
    put("\r\n");
    SetLastError(MARK);
}

static void walk(void *reader, DWORD depth) {
    void *names = NULL;
    HRESULT hr;
    container_of(reader, depth);
    hr = CALL1(reader, READER_ENUM, &names);
    pad(depth);
    show("names", hr);
    if (hr != 0) {
        return;
    }
    for (;;) {
        WCHAR *name = NULL;
        DWORD got = 0;
        if (CALL3(names, ENUM_NEXT, 1, &name, &got) != 0 || got != 1) {
            break;
        }
        ask_name(reader, name, depth);
        CoTaskMemFree(name);
    }
    RELEASE(names);
    SetLastError(MARK);
}

#endif
