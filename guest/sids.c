/*
 * SID を作り・調べ・写し・文字にする縦断シナリオ (advapi32 の InitializeSid・GetSidLengthRequired・IsValidSid・GetLengthSid・
 * CopySid・EqualSid・GetSidIdentifierAuthority・GetSidSubAuthority・GetSidSubAuthorityCount・ConvertSidToStringSidA/W・
 * ConvertStringSidToSidA/W・CreateWellKnownSid・IsWellKnownSid)。
 *
 * - 部分の数 0〜16・255 の大きさと初期化。版と部分の数の壊れた SID・NULL の確かめ。
 * - 写す: 足りる・ちょうど・一つ足りない・0 の入れ物と、壊れた元。等しさ: 版・数・権限・部分の一つずつの違い。
 * - 文字にする: 権限の上の 16 ビットのあるなし、部分の境の値。文字から: 短い名前 (BA など)、大文字小文字、16 進の権限、
 *   余りの文字、空、区切りだけ、溢れる数。
 * - 決まった SID: 種類 0〜130 の答え・大きさ・文字。領域の SID は NULL と、S-1-5-21-1-2-3。入れ物の足りない大きさ。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。機械の SID は書かない (領域は決めた値を渡す)。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    unsigned char value[6];
} AUTHORITY;

IMPORT BOOL WINAPI InitializeSid(void *sid, const AUTHORITY *authority, unsigned char count);
IMPORT DWORD WINAPI GetSidLengthRequired(unsigned char count);
IMPORT BOOL WINAPI IsValidSid(const void *sid);
IMPORT DWORD WINAPI GetLengthSid(const void *sid);
IMPORT BOOL WINAPI CopySid(DWORD size, void *to, const void *from);
IMPORT BOOL WINAPI EqualSid(const void *one, const void *two);
IMPORT AUTHORITY *WINAPI GetSidIdentifierAuthority(const void *sid);
IMPORT DWORD *WINAPI GetSidSubAuthority(const void *sid, DWORD index);
IMPORT unsigned char *WINAPI GetSidSubAuthorityCount(const void *sid);
IMPORT BOOL WINAPI ConvertSidToStringSidA(const void *sid, char **text);
IMPORT BOOL WINAPI ConvertSidToStringSidW(const void *sid, WCHAR **text);
IMPORT BOOL WINAPI ConvertStringSidToSidA(LPCSTR text, void **sid);
IMPORT BOOL WINAPI ConvertStringSidToSidW(const WCHAR *text, void **sid);
IMPORT BOOL WINAPI CreateWellKnownSid(DWORD type, const void *domain, void *sid, DWORD *size);
IMPORT BOOL WINAPI IsWellKnownSid(const void *sid, DWORD type);
IMPORT void *WINAPI LocalFree(void *block);

#define MARK 1234u
#define ROOM 1100u

static unsigned char one[ROOM];
static unsigned char two[ROOM];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void fill(unsigned char *bytes, unsigned char value) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        bytes[i] = value;
    }
}

static void put_bytes(const unsigned char *bytes, DWORD count) {
    static const char DIGITS[] = "0123456789abcdef";
    DWORD i;
    char pair[3];
    pair[2] = 0;
    for (i = 0; i < count; i++) {
        pair[0] = DIGITS[bytes[i] >> 4];
        pair[1] = DIGITS[bytes[i] & 15];
        put(pair);
    }
}

/* 部分 `parts` の SID を手で作る。 */
static void build(unsigned char *sid, unsigned char high, unsigned char low, unsigned char count, const DWORD *parts) {
    DWORD i;
    fill(sid, 0xCD);
    sid[0] = 1;
    sid[1] = count;
    sid[2] = high;
    sid[3] = sid[4] = sid[5] = sid[6] = 0;
    sid[7] = low;
    for (i = 0; i < count; i++) {
        ((DWORD *)(sid + 8))[i] = parts[i];
    }
}

static void lengths(void) {
    static const unsigned char COUNTS[] = {0, 1, 2, 8, 14, 15, 16, 255};
    static const AUTHORITY MARKED = {{1, 2, 3, 4, 5, 6}};
    DWORD i;
    DWORD result;
    DWORD error;
    for (i = 0; i < sizeof COUNTS; i++) {
        SetLastError(MARK);
        result = GetSidLengthRequired(COUNTS[i]);
        error = GetLastError();
        put_value("required count", COUNTS[i]);
        put_value(" result", result);
        put_value(" error", error);
        fill(one, 0xCD);
        SetLastError(MARK);
        result = (DWORD)InitializeSid(one, &MARKED, COUNTS[i]);
        error = GetLastError();
        put_value(" initialize", result);
        put_value(" error", error);
        put(" bytes=");
        put_bytes(one, 12);
        put("\r\n");
    }
}

static void valid(const char *label, const void *sid) {
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)IsValidSid(sid);
    error = GetLastError();
    put("valid ");
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void inspect(void) {
    static const DWORD PARTS[] = {32, 544, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    DWORD i;
    DWORD result;
    DWORD error;
    build(one, 0, 5, 2, PARTS);
    valid("normal", one);
    valid("null", NULL);
    one[0] = 0;
    valid("revision0", one);
    one[0] = 2;
    valid("revision2", one);
    one[0] = 0x11;
    valid("revision17", one);
    build(one, 0, 5, 15, PARTS);
    valid("count15", one);
    build(one, 0, 5, 16, PARTS);
    valid("count16", one);
    build(one, 0, 5, 0, PARTS);
    valid("count0", one);
    for (i = 0; i <= 16; i += 4) {
        build(one, 0, 5, (unsigned char)i, PARTS);
        SetLastError(MARK);
        result = GetLengthSid(one);
        error = GetLastError();
        put_value("length count", i);
        put_value(" result", result);
        put_value(" error", error);
        SetLastError(MARK);
        put_value(" authority_at", (DWORD)((unsigned char *)GetSidIdentifierAuthority(one) - one));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" count_at", (DWORD)(GetSidSubAuthorityCount(one) - one));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" part3_at", (DWORD)((unsigned char *)GetSidSubAuthority(one, 3) - one));
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

static void copy(const char *label, DWORD size) {
    DWORD result;
    DWORD error;
    fill(two, 0xEE);
    SetLastError(MARK);
    result = (DWORD)CopySid(size, two, one);
    error = GetLastError();
    put("copy ");
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put(" bytes=");
    put_bytes(two, 20);
    put("\r\n");
}

static void equal(const char *label) {
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)EqualSid(one, two);
    error = GetLastError();
    put("equal ");
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void copies(void) {
    static const DWORD PARTS[] = {32, 544};
    static const DWORD OTHER[] = {32, 545};
    build(one, 0, 5, 2, PARTS);
    copy("room", 100);
    copy("exact", 16);
    copy("short", 15);
    copy("zero", 0);
    one[0] = 2;
    copy("bad_revision", 100);
    one[0] = 1;
    build(two, 0, 5, 2, PARTS);
    equal("same");
    build(two, 0, 5, 2, OTHER);
    equal("last_part");
    build(two, 0, 5, 1, PARTS);
    equal("count");
    build(two, 0, 4, 2, PARTS);
    equal("authority");
    build(two, 0, 5, 2, PARTS);
    two[0] = 2;
    equal("revision");
    one[0] = 2;
    equal("both_revision2");
}

/* SID を A 版と W 版で文字にし、A の文字と、W が同じ文字かを書く。 */
static void text_of(const char *label, const void *sid) {
    char *text = (char *)0xCDCDCDCDu;
    WCHAR *wide = (WCHAR *)0xCDCDCDCDu;
    DWORD result;
    DWORD error;
    DWORD i;
    BOOL same = TRUE;
    SetLastError(MARK);
    result = (DWORD)ConvertSidToStringSidA(sid, &text);
    error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    SetLastError(MARK);
    result = (DWORD)ConvertSidToStringSidW(sid, &wide);
    put_value(" wide", result);
    put_value(" error", GetLastError());
    if (result) {
        for (i = 0; same && (i == 0 || text[i - 1] != 0); i++) {
            same = wide[i] == (unsigned char)text[i];
        }
        put_value(" same", (DWORD)same);
        put(" text=");
        put(text);
        LocalFree(text);
        LocalFree(wide);
    } else {
        put_value(" out_kept", text == (char *)0xCDCDCDCDu && wide == (WCHAR *)0xCDCDCDCDu);
    }
    put("\r\n");
}

static void texts(void) {
    static const DWORD PARTS[] = {0, 1, 0x7FFFFFFFu, 0x80000000u, 0xFFFFFFFFu, 21, 4294967295u, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static const DWORD ADMINS[] = {32, 544};
    build(one, 0, 5, 2, ADMINS);
    text_of("text admins", one);
    build(one, 0, 5, 0, PARTS);
    text_of("text no_parts", one);
    build(one, 0, 255, 15, PARTS);
    text_of("text fifteen", one);
    build(one, 1, 5, 2, ADMINS);
    text_of("text high_authority", one);
    build(one, 0, 0, 1, PARTS);
    one[4] = 0xFF;
    text_of("text low32_authority", one);
    one[3] = 1;
    text_of("text byte1_authority", one);
    build(one, 0, 5, 16, PARTS);
    text_of("text count16", one);
    build(one, 0, 5, 1, PARTS);
    one[0] = 2;
    text_of("text revision2", one);
    text_of("text null", NULL);
}

static void parse(const char *text) {
    static WCHAR wide[300];
    void *sid = (void *)0xCDCDCDCDu;
    void *sid_w = (void *)0xCDCDCDCDu;
    DWORD result;
    DWORD error;
    DWORD i;
    for (i = 0; i == 0 || text[i - 1] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidA(text, &sid);
    error = GetLastError();
    put("parse [");
    put(text);
    put("]");
    put_value(" result", result);
    put_value(" error", error);
    SetLastError(MARK);
    put_value(" wide", (DWORD)ConvertStringSidToSidW(wide, &sid_w));
    put_value(" error", GetLastError());
    if (result) {
        put(" bytes=");
        put_bytes(sid, GetLengthSid(sid));
        put_value(" same", (DWORD)EqualSid(sid, sid_w));
        LocalFree(sid);
        LocalFree(sid_w);
    } else {
        put_value(" out_kept", sid == (void *)0xCDCDCDCDu);
    }
    put("\r\n");
}

static void parses(void) {
    static const char *const TEXTS[] = {
        "S-1-5-32-544", "s-1-5-32-544", "S-1-5", "S-1-5-", "S-1", "S-1-", "S", "", "S-2-5-32", "S-0-5-32", "S-01-5-32", "S-1-05-032", "S-1-0x5-0x20",
        "S-1-0x100000000-1", "S-1-4294967295-1", "S-1-4294967296-1", "S-1-281474976710655-1", "S-1-281474976710656-1", "S-1-5-4294967295",
        "S-1-5-4294967296", "S-1-5-99999999999", "S-1-5-32-544 ", " S-1-5-32-544", "S-1-5-32-544x", "S-1-5-32--544", "S-1-5-+32", "S-1-5-32,544", "S-1-5-a",
        "S-1-5-1-2-3-4-5-6-7-8-9-10-11-12-13-14-15", "S-1-5-1-2-3-4-5-6-7-8-9-10-11-12-13-14-15-16",
        "BA", "ba", "Ba", "BU", "BG", "WD", "SY", "AU", "AN", "IU", "NU", "SU", "PU", "BO", "RU", "CO", "CG", "LS", "NS", "RC", "OW", "ED", "PS", "AO", "SO", "PO", "RE",
        "RD", "NO", "LU", "MU", "IS", "CY", "AC", "WR", "LW", "ME", "MP", "HI", "SI", "UD", "HA", "RM", "RA", "ES", "MS", "AA", "ER", "CD", "BAX", "B", "ZZ", "DA9",
    };
    DWORD i;
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        parse(TEXTS[i]);
    }
}

static void well_known(void) {
    static const DWORD DOMAIN_PARTS[] = {21, 1, 2, 3};
    DWORD type;
    DWORD i;
    unsigned char domain[ROOM];
    build(domain, 0, 5, 4, DOMAIN_PARTS);
    for (type = 0; type <= 130; type++) {
        DWORD size = ROOM;
        DWORD result;
        DWORD error;
        fill(two, 0xEE);
        SetLastError(MARK);
        result = (DWORD)CreateWellKnownSid(type, NULL, two, &size);
        error = GetLastError();
        put_value("known type", type);
        put_value(" result", result);
        put_value(" error", error);
        put_value(" size", size);
        if (!result) {
            size = ROOM;
            SetLastError(MARK);
            result = (DWORD)CreateWellKnownSid(type, domain, two, &size);
            error = GetLastError();
            put_value(" domain", result);
            put_value(" error", error);
            put_value(" size", size);
        }
        if (result) {
            put(" bytes=");
            put_bytes(two, size);
            SetLastError(MARK);
            put_value(" is", (DWORD)IsWellKnownSid(two, type));
            put_value(" error", GetLastError());
            for (i = 0; i <= 130; i++) {
                if (i != type && IsWellKnownSid(two, i)) {
                    put_value(" also", i);
                }
            }
        }
        put("\r\n");
    }
    for (i = 0; i <= 17; i++) {
        DWORD size = i;
        DWORD result;
        DWORD error;
        fill(two, 0xEE);
        SetLastError(MARK);
        result = (DWORD)CreateWellKnownSid(26, NULL, two, &size);
        error = GetLastError();
        put_value("known.room size", i);
        put_value(" result", result);
        put_value(" error", error);
        put_value(" size", size);
        put(" bytes=");
        put_bytes(two, 4);
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sids: start\r\n");
    lengths();
    inspect();
    copies();
    texts();
    parses();
    well_known();
    put("sids: end\r\n");
    ExitProcess(42);
}
