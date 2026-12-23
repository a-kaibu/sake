/*
 * SID の文字と決まった SID の縁の縦断シナリオ (advapi32 の ConvertStringSidToSidA/W・ConvertSidToStringSidA・CreateWellKnownSid・
 * IsWellKnownSid)。guest/sids.c の続き。
 *
 * - 短い名前 (BA など): 英大文字と数字の 2 文字の 1296 組の全てを変換し、通ったものを書く (機械か領域の番号を含む SID は、
 *   最後の部分だけを書く)。
 * - 数の終わりの文字: S-1-5-32 の後に、印字できる 95 文字の全てを一つずつ付ける。短い名前の後にも。
 * - 0x の書き方、部分の数の多いもの、版の溢れるもの、NULL の引数。
 * - 16 進の版の後の数の読み方、全角の文字、版 17 (下の 4 ビットが 1) の SID の文字、触れない SID。
 * - 決まった SID: 種類の外の番号、NULL の入れ物、版の壊れた領域、部分の多い領域と少ない領域。種類 0〜120 のうち、
 *   ログオンの SID・部分の数の違う領域の SID などに当てはまる種類の全て。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI GetLengthSid(const void *sid);
IMPORT BOOL WINAPI ConvertSidToStringSidA(const void *sid, char **text);
IMPORT BOOL WINAPI ConvertSidToStringSidW(const void *sid, WCHAR **text);
IMPORT BOOL WINAPI ConvertStringSidToSidA(LPCSTR text, void **sid);
IMPORT BOOL WINAPI ConvertStringSidToSidW(const WCHAR *text, void **sid);
IMPORT BOOL WINAPI CreateWellKnownSid(DWORD type, const void *domain, void *sid, DWORD *size);
IMPORT BOOL WINAPI IsWellKnownSid(const void *sid, DWORD type);
IMPORT BOOL WINAPI IsValidSid(const void *sid);
IMPORT void *WINAPI LocalFree(void *block);

#define MARK 1234u
#define UNSET ((void *)0xCDCDCDCDu)

static unsigned char one[80];
static unsigned char two[80];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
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

static void build(unsigned char *sid, unsigned char low, unsigned char count, const DWORD *parts) {
    DWORD i;
    for (i = 0; i < 80; i++) {
        sid[i] = 0;
    }
    sid[0] = 1;
    sid[1] = count;
    sid[7] = low;
    for (i = 0; i < count; i++) {
        ((DWORD *)(sid + 8))[i] = parts[i];
    }
}

/* S-1-5-21-…-番号 は機械か領域の番号を含むので、最後の部分だけを書く。 */
static void put_sid(const unsigned char *sid) {
    if (sid[1] == 5 && sid[7] == 5 && ((const DWORD *)(sid + 8))[0] == 21) {
        put_value(" machine_part", ((const DWORD *)(sid + 8))[4]);
    } else {
        put(" bytes=");
        put_bytes(sid, GetLengthSid(sid));
    }
}

static void aliases(void) {
    static const char LETTERS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    DWORD refused = 0;
    DWORD other_error = 0;
    DWORD i;
    DWORD j;
    char name[3];
    name[2] = 0;
    for (i = 0; i < 36; i++) {
        for (j = 0; j < 36; j++) {
            void *sid = UNSET;
            BOOL done;
            DWORD error;
            name[0] = LETTERS[i];
            name[1] = LETTERS[j];
            SetLastError(MARK);
            done = ConvertStringSidToSidA(name, &sid);
            error = GetLastError();
            if (!done && error == 0x539 && sid == UNSET) {
                refused++;
                continue;
            }
            other_error += !done;
            put("alias ");
            put(name);
            put_value(" result", (DWORD)done);
            put_value(" error", error);
            if (done) {
                put_sid(sid);
                LocalFree(sid);
            }
            put("\r\n");
        }
    }
    put_value("alias.refused", refused);
    put_value(" other_error", other_error);
    put("\r\n");
}

static void parse(const char *label, const char *text) {
    void *sid = UNSET;
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidA(text, &sid);
    error = GetLastError();
    put(label);
    put(" [");
    put(text);
    put("]");
    put_value(" result", result);
    put_value(" error", error);
    if (result) {
        put_sid(sid);
        LocalFree(sid);
    } else {
        put_value(" out_kept", sid == UNSET);
        put_value(" out_null", sid == NULL);
    }
    put("\r\n");
}

/* `head` の後に印字できる文字の一つを付けた名前の答え。よくある答え (断って出力先に触れない) は数だけ書く。 */
static void endings(const char *head) {
    char text[16];
    DWORD length = 0;
    DWORD common = 0;
    DWORD unit;
    while (head[length] != 0) {
        text[length] = head[length];
        length++;
    }
    text[length + 1] = 0;
    for (unit = 0x20; unit < 0x7F; unit++) {
        void *sid = UNSET;
        BOOL done;
        text[length] = (char)unit;
        SetLastError(MARK);
        done = ConvertStringSidToSidA(text, &sid);
        if (!done && GetLastError() == 0x539 && sid == UNSET) {
            common++;
            continue;
        }
        if (done) {
            LocalFree(sid);
        }
        parse("ending", text);
    }
    put("ending.common [");
    put(head);
    put_value("]", common);
    put("\r\n");
}

static void forms(void) {
    static const char *const TEXTS[] = {
        "S-1-0X5-32", "S-1-0x-32", "S-1-5-0x", "S-1-0x5-0x1FFFFFFFF", "S-1-0xFFFFFFFFFFFF-1", "S-1-0x1000000000000-1", "S-1-0x100000005-0xabcdef", "S-0x1-5-32", "S-1-18446744073709551616-1",
        "S-255-5-32", "S-256-5-32", "S-257-5-32", "S-4294967296-5-32", "S-1-5-010", "S-1-5-32-", "S-1--5-32", "S--1-5-32", "S1-5-32", "S-1-5-32-544,BA", "BA,BA", "S-1-5-32;", "S-1-5-32)",
        "S-1-5-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1-1", "S-A-5-32", "S-1-A-32", "SY-1", "S-1-5-32\n", "\xEF\xBC\xB3-1-5-32",
    };
    static WCHAR fullwidth[] = {'S', '-', '1', '-', '5', '-', 0xFF13, 0};
    static WCHAR arabic[] = {'S', '-', '1', '-', '5', '-', 0x0663, 0};
    DWORD i;
    void *sid = UNSET;
    DWORD result;
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        parse("form", TEXTS[i]);
    }
    SetLastError(MARK);
    put_value("wide.fullwidth", (DWORD)ConvertStringSidToSidW(fullwidth, &sid));
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" arabic", (DWORD)ConvertStringSidToSidW(arabic, &sid));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidA(NULL, &sid);
    put_value("null.text", result);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidW(NULL, &sid);
    put_value(" wide", result);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidA("BA", NULL);
    put_value(" out", result);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    result = (DWORD)ConvertStringSidToSidW(L"BA", NULL);
    put_value(" wide", result);
    put_value(" error", GetLastError());
    build(one, 5, 0, NULL);
    SetLastError(MARK);
    result = (DWORD)ConvertSidToStringSidA(one, NULL);
    put_value(" text_out", result);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    result = (DWORD)ConvertSidToStringSidW(one, NULL);
    put_value(" wide", result);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void create(const char *label, DWORD type, const void *domain, void *sid, DWORD size) {
    DWORD left = size;
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)CreateWellKnownSid(type, domain, sid, &left);
    error = GetLastError();
    put("create ");
    put(label);
    put_value(" type", type);
    put_value(" given", size);
    put_value(" result", result);
    put_value(" error", error);
    put_value(" size", left);
    if (result) {
        put(" bytes=");
        put_bytes(sid, left);
    }
    put("\r\n");
}

static void matching(const char *label, const void *sid) {
    DWORD type;
    DWORD other_error = 0;
    put("matches ");
    put(label);
    for (type = 0; type <= 130; type++) {
        SetLastError(MARK);
        if (IsWellKnownSid(sid, type)) {
            put_value(" type", type);
            put_value(" error", GetLastError());
        } else {
            other_error += GetLastError() != MARK;
        }
    }
    put_value(" refused_with_other_error", other_error);
    SetLastError(MARK);
    type = (DWORD)IsWellKnownSid(sid, 0xFFFFFFFFu);
    put_value(" type_minus1", type);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void well_known(void) {
    static const DWORD DOMAIN_PARTS[] = {21, 1, 2, 3, 500, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15};
    static const DWORD LOGON[] = {5, 1, 2, 3};
    static const DWORD SHORT_DOMAIN[] = {21, 500};
    static const DWORD NOT_DOMAIN[] = {22, 1, 2, 3, 500};
    static const DWORD BUILTIN[] = {32, 544, 1};
    static const DWORD NTLM[] = {64, 10};
    static const DWORD TYPES[] = {21, 80, 83, 121, 122, 123, 130, 0xFFFFFFFFu, 26, 38};
    DWORD i;
    build(one, 5, 4, DOMAIN_PARTS);
    for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
        create("null_sid", TYPES[i], NULL, NULL, 0);
        create("null_sid_domain", TYPES[i], one, NULL, 0);
    }
    create("short_domain_room", 38, one, two, 27);
    create("exact_domain_room", 38, one, two, 28);
    create("unused_domain", 26, one, two, 80);
    one[0] = 2;
    create("broken_domain", 38, one, two, 80);
    create("broken_unused_domain", 26, one, two, 80);
    build(one, 5, 15, DOMAIN_PARTS);
    create("full_domain", 38, one, two, 80);
    build(one, 5, 14, DOMAIN_PARTS);
    create("long_domain", 38, one, two, 80);
    build(one, 5, 1, DOMAIN_PARTS);
    create("one_part_domain", 38, one, two, 80);
    build(one, 5, 0, DOMAIN_PARTS);
    create("empty_domain", 38, one, two, 80);
    build(one, 9, 4, NOT_DOMAIN);
    create("other_authority", 38, one, two, 80);
    build(one, 5, 5, DOMAIN_PARTS);
    matching("domain_admin", one);
    build(one, 5, 6, DOMAIN_PARTS);
    matching("domain_admin_and_more", one);
    build(one, 5, 2, SHORT_DOMAIN);
    matching("short_domain", one);
    build(one, 5, 5, NOT_DOMAIN);
    matching("not_domain", one);
    build(one, 5, 3, LOGON);
    matching("logon", one);
    build(one, 5, 4, LOGON);
    matching("logon_and_more", one);
    build(one, 5, 2, LOGON);
    matching("logon_short", one);
    build(one, 5, 2, BUILTIN);
    matching("admins", one);
    build(one, 5, 3, BUILTIN);
    matching("admins_and_more", one);
    build(one, 5, 2, BUILTIN);
    one[0] = 2;
    matching("admins_revision2", one);
    build(one, 5, 2, NTLM);
    matching("ntlm", one);
    build(one, 5, 0, NTLM);
    matching("authority_only", one);
}

static void radices(void) {
    static const char *const TEXTS[] = {
        "S-0x1-10-10-10", "S-0x1-0x10-10-10", "S-1-0x10-10-10", "S-1-10-0x10-10", "S-0x1-5-ff", "S-1-0x5-ff", "S-1-5-0x10-ff", "S-0x1-5-010", "S-0x1-5-0x10", "S-0x1-A-1", "S-0x1-5-1FFFFFFFF",
        "S-0X01-5-20", "S-0x1-5-20-30", "S-0x1-5-0x20-30",
    };
    static const WCHAR WIDE[][16] = {
        {0xFF33, '-', '1', '-', '5', '-', '3', '2', 0}, {'S', 0xFF0D, '1', '-', '5', '-', '3', '2', 0}, {'S', '-', '1', '-', '5', '-', 0xFF13, 0xFF12, 0}, {'S', '-', 0xFF11, '-', 0xFF15, '-', '3', '2', 0},
        {0xFF22, 0xFF21, 0}, {'S', '-', '1', '-', '5', '-', '0', 'x', 0xFF21, 0}, {'S', '-', '1', '-', '5', '-', '0', 0xFF58, '1', 0}, {'S', '-', '1', '-', '5', '-', 0xFF10, 'x', '1', 0},
        {'S', '-', '1', '-', '5', '-', '3', 0xFF1B, 0}, {'S', '-', '1', '-', '5', '-', '3', '2', 0xFF0D, '1', 0}, {'S', '-', '1', '-', '5', '-', '1', 0x0663, 0}, {'S', '-', '1', '-', '5', '-', '3', 0x00B2, 0},
    };
    DWORD i;
    char *text = NULL;
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        parse("radix", TEXTS[i]);
    }
    for (i = 0; i < sizeof WIDE / sizeof WIDE[0]; i++) {
        void *sid = UNSET;
        DWORD result;
        SetLastError(MARK);
        result = (DWORD)ConvertStringSidToSidW(WIDE[i], &sid);
        put_value("wide", i);
        put_value(" result", result);
        put_value(" error", GetLastError());
        if (result) {
            put_sid(sid);
            LocalFree(sid);
        } else {
            put_value(" out_kept", sid == UNSET);
        }
        put("\r\n");
    }
    build(one, 5, 1, &i);
    ((DWORD *)(one + 8))[0] = 7;
    one[0] = 17;
    SetLastError(MARK);
    put_value("revision17", (DWORD)ConvertSidToStringSidA(one, &text));
    put_value(" error", GetLastError());
    put(" text=");
    put(text == NULL ? "none" : text);
    put("\r\n");
    SetLastError(MARK);
    put_value("unreadable valid", (DWORD)IsValidSid((const void *)0x1000u));
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" known", (DWORD)IsWellKnownSid((const void *)0x1000u, 26));
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" null_known", (DWORD)IsWellKnownSid(NULL, 26));
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" text", (DWORD)ConvertSidToStringSidA((const void *)0x1000u, &text));
    put_value(" error", GetLastError());
    put("\r\n");
    create("unreadable_domain", 38, (const void *)0x1000u, two, 80);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sidtext: start\r\n");
    aliases();
    endings("S-1-5-32");
    endings("BA");
    endings("S-1-5-0x2");
    endings("S-1-5");
    forms();
    well_known();
    radices();
    put("sidtext: end\r\n");
    ExitProcess(42);
}
