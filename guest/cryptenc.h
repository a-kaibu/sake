/*
 * CryptBinaryToStringA・W を呼び、答えと長さと最後のエラーを書く道具。cryptenc.c と cryptroom.c が使う。
 */
#ifndef CRYPTENC_H
#define CRYPTENC_H

#include "cryptrow.h"

#define ROOM 320u

static char narrow[ROOM];
static WCHAR wide[ROOM];

typedef struct {
    BOOL answer;
    DWORD count;
    DWORD error;
} RESULT;

static RESULT call_a(const unsigned char *bytes, DWORD size, DWORD flags, char *text, DWORD count) {
    RESULT got;
    got.count = count;
    SetLastError(MARK);
    got.answer = CryptBinaryToStringA(bytes, size, flags, text, &got.count);
    got.error = GetLastError();
    return got;
}

static RESULT call_w(const unsigned char *bytes, DWORD size, DWORD flags, WCHAR *text, DWORD count) {
    RESULT got;
    got.count = count;
    SetLastError(MARK);
    got.answer = CryptBinaryToStringW(bytes, size, flags, text, &got.count);
    got.error = GetLastError();
    return got;
}

static void clear(void) {
    DWORD *bytes = (DWORD *)(void *)narrow;
    DWORD *units = (DWORD *)(void *)wide;
    DWORD i;
    for (i = 0; i < ROOM / 4; i++) {
        bytes[i] = 0x23232323u;
    }
    for (i = 0; i < ROOM / 2; i++) {
        units[i] = 0x00230023u;
    }
}

static void add_result(RESULT got) {
    add((char)('0' + got.answer));
    add_text(" ");
    add_number(got.count);
    add_error(got.error);
}

#endif
