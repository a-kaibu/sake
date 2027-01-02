/*
 * 国と表示言語を調べる関数 (GetUserGeoID・GetGeoInfoA・W・GetUserPreferredUILanguages・GetSystemPreferredUILanguages・
 * GetThreadPreferredUILanguages・SetThreadPreferredUILanguages)、GetTempPath2A・W、パッケージの名前の関数、DEP の方針の
 * 関数、AppPolicyGetWindowingModel・AppPolicyGetShowDeveloperDiagnostic。
 *
 * 一行は `名前=答え error=最後のエラー (前に 1234)` と、書かれた値か入れ物の UTF-16 の単位 (前に 0xCCCC で埋める)。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT long WINAPI GetUserGeoID(DWORD class);
IMPORT int WINAPI GetGeoInfoW(long geo, DWORD type, WCHAR16 *data, int size, unsigned short language);
IMPORT int WINAPI GetGeoInfoA(long geo, DWORD type, char *data, int size, unsigned short language);
IMPORT BOOL WINAPI GetUserPreferredUILanguages(DWORD flags, DWORD *count, WCHAR16 *buffer, DWORD *size);
IMPORT BOOL WINAPI GetSystemPreferredUILanguages(DWORD flags, DWORD *count, WCHAR16 *buffer, DWORD *size);
IMPORT BOOL WINAPI GetThreadPreferredUILanguages(DWORD flags, DWORD *count, WCHAR16 *buffer, DWORD *size);
IMPORT BOOL WINAPI SetThreadPreferredUILanguages(DWORD flags, const WCHAR16 *list, DWORD *count);
IMPORT DWORD WINAPI GetTempPath2A(DWORD size, char *buffer);
IMPORT DWORD WINAPI GetTempPath2W(DWORD size, WCHAR16 *buffer);
IMPORT DWORD WINAPI GetTempPathW(DWORD size, WCHAR16 *buffer);
IMPORT long WINAPI GetCurrentPackageId(DWORD *length, void *buffer);
IMPORT long WINAPI GetCurrentPackageFullName(DWORD *length, WCHAR16 *name);
IMPORT BOOL WINAPI SetProcessDEPPolicy(DWORD flags);
IMPORT BOOL WINAPI GetProcessDEPPolicy(HANDLE process, DWORD *flags, BOOL *permanent);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT long WINAPI AppPolicyGetWindowingModel(HANDLE token, int *policy);
IMPORT long WINAPI AppPolicyGetShowDeveloperDiagnostic(HANDLE token, int *policy);

#define MARK 1234u
#define ROOM 96
#define U(text) ((const WCHAR16 *)u"" text)

static WCHAR16 wide[ROOM];
static char narrow[ROOM];

static void clear(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
        narrow[i] = (char)0xCC;
    }
}

static void head(const char *name, DWORD index, DWORD got, DWORD error) {
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void unit(DWORD value) {
    char text[6];
    int i;
    text[0] = ' ';
    for (i = 0; i < 4; i++) {
        text[1 + i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
    }
    text[5] = 0;
    put(text);
}

/* 末尾の 0xCCCC (書かれていない所) の手前まで出す。 */
static void units(void) {
    int i, end = ROOM;
    while (end > 0 && wide[end - 1] == 0xCCCC) {
        end--;
    }
    for (i = 0; i < end; i++) {
        unit(wide[i]);
    }
}

static void bytes(void) {
    int i, end = ROOM;
    while (end > 0 && narrow[end - 1] == (char)0xCC) {
        end--;
    }
    for (i = 0; i < end; i++) {
        unit((unsigned char)narrow[i]);
    }
}

static void geo(long id, DWORD type, int size) {
    int got;
    clear();
    SetLastError(MARK);
    got = GetGeoInfoW(id, type, size < 0 ? NULL : wide, size < 0 ? 0 : size, 0);
    head("w", type, (DWORD)got, GetLastError());
    units();
    put("\r\n");
}

static void geo_a(long id, DWORD type, int size) {
    int got;
    clear();
    SetLastError(MARK);
    got = GetGeoInfoA(id, type, size < 0 ? NULL : narrow, size < 0 ? 0 : size, 0);
    head("a", type, (DWORD)got, GetLastError());
    bytes();
    put("\r\n");
}

typedef BOOL(WINAPI *Preferred)(DWORD, DWORD *, WCHAR16 *, DWORD *);

/* size が負なら入れ物を NULL にして大きさ 0、null_size なら大きさの番地を NULL。 */
static void preferred(const char *name, Preferred call, DWORD flags, int size) {
    DWORD count = 0xCCCCCCCCu, length_ = size < 0 ? 0 : (DWORD)size;
    BOOL got;
    DWORD error;
    clear();
    SetLastError(MARK);
    got = call(flags, &count, size < 0 ? NULL : wide, &length_);
    error = GetLastError();
    head(name, flags, (DWORD)got, error);
    put(" count=");
    put_hex(count);
    put(" size=");
    put_hex(length_);
    units();
    put("\r\n");
}

static void set(const char *name, DWORD flags, const WCHAR16 *list) {
    DWORD count = 0xCCCCCCCCu, error;
    BOOL got;
    SetLastError(MARK);
    got = SetThreadPreferredUILanguages(flags, list, &count);
    error = GetLastError();
    head(name, flags, (DWORD)got, error);
    put(" count=");
    put_hex(count);
    put("\r\n");
    preferred("after", GetThreadPreferredUILanguages, 8u, 64);
}

static void package(const char *name, long got, DWORD length_) {
    head(name, 0, (DWORD)got, GetLastError());
    put(" length=");
    put_hex(length_);
    put("\r\n");
}

static void policy(const char *name, long(WINAPI *call)(HANDLE, int *), long token) {
    int value = -1;
    long got;
    SetLastError(MARK);
    got = call((HANDLE)(__INTPTR_TYPE__)token, &value);
    head(name, (DWORD)token, (DWORD)got, GetLastError());
    put(" policy=");
    put_hex((DWORD)value);
    put("\r\n");
}

static void geos(void) {
    static const DWORD classes[] = {16u, 14u, 0u, 1u};
    DWORD i, type;
    long got;
    for (i = 0; i < 4; i++) {
        SetLastError(MARK);
        got = GetUserGeoID(classes[i]);
        head("geo", classes[i], (DWORD)got, GetLastError());
        put("\r\n");
    }
    for (type = 0; type <= 19; type++) {
        geo(244, type, ROOM);
        geo(244, type, -1);
    }
    for (type = 1; type <= 18; type++) {
        geo(122, type, ROOM);
    }
    geo(244, 4u, 3);
    geo(244, 4u, 2);
    geo(244, 4u, 1);
    geo(244, 8u, 5);
    geo(99999, 4u, ROOM);
    geo(0, 4u, ROOM);
    geo(99999, 100u, ROOM);
    geo_a(244, 4u, ROOM);
    geo_a(244, 4u, -1);
    geo_a(244, 4u, 2);
    geo_a(244, 8u, ROOM);
    geo_a(99999, 4u, ROOM);
}

static void languages(void) {
    static const DWORD flags[] = {0u, 4u, 8u, 12u, 1u, 0x10u, 0x18u, 0x28u, 0x38u, 0x48u};
    DWORD i;
    for (i = 0; i < 10; i++) {
        preferred("user", GetUserPreferredUILanguages, flags[i], 64);
        preferred("system", GetSystemPreferredUILanguages, flags[i], 64);
        preferred("thread", GetThreadPreferredUILanguages, flags[i], 64);
    }
    preferred("user_query", GetUserPreferredUILanguages, 8u, -1);
    preferred("user_zero", GetUserPreferredUILanguages, 8u, 0);
    preferred("user_small", GetUserPreferredUILanguages, 8u, 3);
    preferred("user_short", GetUserPreferredUILanguages, 8u, 6);
    preferred("user_exact", GetUserPreferredUILanguages, 8u, 7);
    preferred("thread_query", GetThreadPreferredUILanguages, 8u, -1);
    preferred("thread_small", GetThreadPreferredUILanguages, 8u, 3);
    preferred("system_small", GetSystemPreferredUILanguages, 8u, 3);
    set("set", 8u, U("ja-JP\0fr-FR\0"));
    preferred("merged", GetThreadPreferredUILanguages, 0x38u, 64);
    preferred("merged_ids", GetThreadPreferredUILanguages, 0x34u, 64);
    preferred("own_only", GetThreadPreferredUILanguages, 0x48u, 64);
    preferred("ids", GetThreadPreferredUILanguages, 4u, 64);
    preferred("user_after", GetUserPreferredUILanguages, 8u, 64);
    set("set_ids", 4u, U("0407\0"));
    set("set_unknown", 8u, U("xx-YY\0"));
    set("set_mixed", 8u, U("xx-YY\0de-DE\0"));
    set("set_twice", 8u, U("de-de\0de-DE\0"));
    set("set_many", 8u, U("ja-JP\0fr-FR\0de-DE\0it-IT\0es-ES\0ko-KR\0"));
    set("set_empty", 8u, U("\0"));
    set("set_null", 8u, NULL);
    set("set_both", 12u, U("ja-JP\0"));
    set("set_bare", 0u, U("ja-JP\0"));
    set("reset", 0u, NULL);
}

static void shown(const char *name, DWORD flags) {
    preferred(name, GetThreadPreferredUILanguages, flags, 64);
}

static void lists(const char *name, DWORD flags, const WCHAR16 *list) {
    set(name, flags, list);
    shown("all", 0x38u);
    shown("own", 0x48u);
}

static void more_languages(void) {
    put("more\r\n");
    lists("en_us", 8u, U("en-US\0"));
    lists("en_first", 8u, U("en-US\0ja-JP\0"));
    lists("en_last", 8u, U("de-DE\0en-US\0"));
    lists("en", 8u, U("en\0"));
    lists("en_gb", 8u, U("en-GB\0"));
    lists("neutral", 8u, U("ja\0"));
    lists("script", 8u, U("zh-Hans\0"));
    lists("lower", 8u, U("pt-br\0"));
    lists("pair", 8u, U("fr-FR\0fr-CA\0"));
    lists("id_short", 4u, U("411\0"));
    lists("id_unknown", 4u, U("ffff\0"));
    lists("id_twice", 4u, U("0411\0" "0411\0" "040c\0"));
    lists("two", 8u, U("ja-JP\0fr-FR\0"));
    shown("only_system", 0x10u);
    shown("only_user", 0x20u);
    shown("only_thread", 0x40u);
    shown("system_user", 0x30u);
    shown("ids_only", 0x44u);
    set("reset", 0u, NULL);
    shown("only_user", 0x20u);
    shown("only_thread", 0x40u);
}

static void others(void) {
    DWORD size, length_, flags;
    BOOL permanent, got;
    long code;
    static const int sizes[] = {0, 1, ROOM};
    for (size = 0; size < 3; size++) {
        DWORD a, b, error;
        clear();
        SetLastError(MARK);
        a = GetTempPath2W((DWORD)sizes[size], wide);
        error = GetLastError();
        clear();
        b = GetTempPathW((DWORD)sizes[size], wide);
        head("temp2w", (DWORD)sizes[size], a == b, error);
        put("\r\n");
        clear();
        SetLastError(MARK);
        a = GetTempPath2A((DWORD)sizes[size], narrow);
        head("temp2a", (DWORD)sizes[size], a == b, GetLastError());
        put("\r\n");
    }
    length_ = 0;
    SetLastError(MARK);
    code = GetCurrentPackageId(&length_, NULL);
    package("id", code, length_);
    length_ = 64;
    SetLastError(MARK);
    code = GetCurrentPackageId(&length_, narrow);
    package("id_room", code, length_);
    SetLastError(MARK);
    code = GetCurrentPackageId(NULL, narrow);
    package("id_null", code, 0);
    length_ = 0;
    SetLastError(MARK);
    code = GetCurrentPackageFullName(&length_, NULL);
    package("name", code, length_);
    SetLastError(MARK);
    code = GetCurrentPackageFullName(NULL, wide);
    package("name_null", code, 0);

    for (size = 0; size < 4; size++) {
        flags = 0xCCCCCCCCu;
        permanent = 7;
        SetLastError(MARK);
        got = GetProcessDEPPolicy(GetCurrentProcess(), &flags, &permanent);
        head("dep", size, (DWORD)got, GetLastError());
        put(" flags=");
        put_hex(flags);
        put(" permanent=");
        put_hex((DWORD)permanent);
        put("\r\n");
        SetLastError(MARK);
        got = SetProcessDEPPolicy(size);
        head("set_dep", size, (DWORD)got, GetLastError());
        put("\r\n");
    }
    SetLastError(MARK);
    got = SetProcessDEPPolicy(0x80u);
    head("set_dep", 0x80u, (DWORD)got, GetLastError());
    put("\r\n");

    policy("windowing", AppPolicyGetWindowingModel, -4);
    policy("windowing", AppPolicyGetWindowingModel, -5);
    policy("windowing", AppPolicyGetWindowingModel, -6);
    policy("windowing", AppPolicyGetWindowingModel, 0);
    policy("diagnostic", AppPolicyGetShowDeveloperDiagnostic, -4);
    policy("diagnostic", AppPolicyGetShowDeveloperDiagnostic, -5);
    policy("diagnostic", AppPolicyGetShowDeveloperDiagnostic, -6);
    policy("diagnostic", AppPolicyGetShowDeveloperDiagnostic, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("region: start\r\n");
    geos();
    languages();
    others();
    more_languages();
    put("region: done\r\n");
    ExitProcess(42);
}
