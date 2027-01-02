/*
 * 地域の名前の解決、終了の順番、止まっていた時間を除く経過時間、CPU の拡張の状態の問い合わせ:
 * ResolveLocaleName、SetProcessShutdownParameters と GetProcessShutdownParameters、QueryUnbiasedInterruptTime、
 * GetEnabledXStateFeatures。
 *
 * 一行は `名前.番号=答え error=最後のエラー (前に 1234)` と書かれた値。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT int WINAPI ResolveLocaleName(const WCHAR16 *name, WCHAR16 *resolved, int length);
IMPORT BOOL WINAPI SetProcessShutdownParameters(DWORD level, DWORD flags);
IMPORT BOOL WINAPI GetProcessShutdownParameters(DWORD *level, DWORD *flags);
IMPORT BOOL WINAPI QueryUnbiasedInterruptTime(unsigned long long *time);
IMPORT unsigned long long WINAPI GetEnabledXStateFeatures(void);
IMPORT BOOL WINAPI EnumSystemLocalesEx(BOOL(WINAPI *each)(const WCHAR16 *, DWORD, long), DWORD flags, long parameter, void *reserved);

#define MARK 1234u

static void head(const char *name, DWORD index, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void end(void) {
    put("\r\n");
    SetLastError(MARK);
}

static void text_of(const WCHAR16 *wide) {
    char narrow[100];
    DWORD i;
    for (i = 0; i < 99 && wide[i] != 0 && wide[i] != 0x5555; i++) {
        narrow[i] = wide[i] < 128 ? (char)wide[i] : '?';
    }
    narrow[i] = 0;
    put(narrow);
}

static void text(const WCHAR16 *wide) {
    put(" text=");
    text_of(wide);
}

static void resolve(DWORD index, const char *name, int length, int null_out) {
    WCHAR16 wide[100], resolved[100];
    DWORD i;
    int got;
    if (name != NULL) {
        for (i = 0; name[i] != 0; i++) {
            wide[i] = (WCHAR16)name[i];
        }
        wide[i] = 0;
    }
    for (i = 0; i < 100; i++) {
        resolved[i] = 0x5555;
    }
    SetLastError(MARK);
    got = ResolveLocaleName(name == NULL ? NULL : wide, null_out ? NULL : resolved, length);
    head("resolve", index, (DWORD)got);
    field("first", resolved[0]);
    text(resolved);
    end();
}

static void locales(void) {
    static const char *const names[] = {
        "en-US", "EN-us", "en_US", "en", "ja", "ja-JP", "ja-JP-x-any", "en-ZZ", "ja-US", "xx", "xx-XX",
        "zh", "zh-Hans", "zh-Hant", "zh-HK", "de", "fr-CA", "sr-Latn", "english", "en-US ", "-", "en-",
        "de-DE_phoneb", "!x-sys-default-locale", "en-Latn-US", "de-Latn", "pt", "es", "nb", "no",
        "en-Latn-GB", "en-Latn", "zh-Hant-TW", "zh-Hans-CN", "zh-Hans-HK", "sr-Cyrl-ME", "sr-RS", "sr-ME", "az-AZ",
        "de-ZZ_phoneb", "ja-JP_radstr", "zh-CN_stroke", "en_", "-en", "en--US", "en-US-x", "en-001", "es-419", "en-150",
        "iv", "und", "x-y", "i", "abc", "en.US", "en US", "en*", " en", "en\t", "en-GB-oed", "qps-ploc",
        "en--GB", "zh--TW", "en-Latn-GB-x", "en-GB-Latn", "ja-Latn-US", "en-US!", "english-US", "en-US-u-co-phonebk", "aaaaaaaaa", "ja-abcdefghij", "en-U", "en-USA", "en-US-US", "fil", "fil-PH", "haw",
    };
    DWORD i;
    DWORD count = sizeof(names) / sizeof(names[0]);
    for (i = 0; i < count; i++) {
        resolve(i, names[i], 100, 0);
    }
    resolve(count, NULL, 100, 0);
    resolve(count + 1, "", 100, 0);
    resolve(count + 2, "en-US", 0, 1);
    resolve(count + 3, "en-US", 0, 0);
    resolve(count + 4, "en-US", 3, 0);
    resolve(count + 5, "en-US", 6, 0);
    resolve(count + 6, "en-US", 5, 0);
    resolve(count + 7, "en-US", 6, 1);
    resolve(count + 8, "en-US", -1, 0);
    resolve(count + 9, "xx-XX", 0, 1);
}

/* 列挙される名前のうち二文字のもの (aa から zz の番号)。 */
static unsigned char two_letter[26 * 26];

static int resolved_as(const WCHAR16 *name, WCHAR16 *resolved) {
    resolved[0] = 0;
    return ResolveLocaleName(name, resolved, 85);
}

static int same_wide(const WCHAR16 *a, const WCHAR16 *b) {
    DWORD i;
    for (i = 0; a[i] != 0 && a[i] == b[i]; i++) {
    }
    return a[i] == b[i];
}

static void pair(const char *kind, const WCHAR16 *name, const WCHAR16 *resolved) {
    put(kind);
    put(".");
    text_of(name);
    put(">");
    text_of(resolved);
    put("\r\n");
}

static int small(WCHAR16 unit) {
    return unit >= 'a' && unit <= 'z';
}

/* 列挙される地域ごとに、自分と違う地域に解決される名前と、知らない国を付けた名前が言語と違う解決になる名前を書く。 */
static BOOL WINAPI each(const WCHAR16 *name, DWORD flags, long parameter) {
    static WCHAR16 resolved[85], unknown[90], other[85];
    DWORD n;
    (void)parameter;
    if (small(name[0]) && small(name[1]) && name[2] == 0) {
        two_letter[(name[0] - 'a') * 26 + (name[1] - 'a')] = 1;
    }
    resolved_as(name, resolved);
    if (!same_wide(name, resolved)) {
        pair("own", name, resolved);
    }
    if (flags & 0x10u) {
        for (n = 0; name[n] != 0; n++) {
            unknown[n] = name[n];
        }
        unknown[n] = '-';
        unknown[n + 1] = 'Z';
        unknown[n + 2] = 'Z';
        unknown[n + 3] = 0;
        resolved_as(unknown, other);
        if (!same_wide(other, resolved)) {
            pair("zz", name, other);
        }
    }
    return 1;
}

static void every_locale(void) {
    static WCHAR16 name[3], resolved[85];
    DWORD a, b;
    EnumSystemLocalesEx(each, 0x3u, 0, NULL);
    for (a = 0; a < 26; a++) {
        for (b = 0; b < 26; b++) {
            name[0] = (WCHAR16)('a' + a);
            name[1] = (WCHAR16)('a' + b);
            if (!two_letter[a * 26 + b] && resolved_as(name, resolved) > 1) {
                pair("code", name, resolved);
            }
        }
    }
}

static void shutdown_get(DWORD index) {
    DWORD level = 0x55u, flags = 0x55u;
    BOOL got = GetProcessShutdownParameters(&level, &flags);
    head("get", index, (DWORD)got);
    field("level", level);
    field("flags", flags);
    end();
}

static void shutdown_set(DWORD index, DWORD level, DWORD flags) {
    BOOL got = SetProcessShutdownParameters(level, flags);
    head("set", index, (DWORD)got);
    end();
    shutdown_get(index + 1);
}

static void queries(void) {
    unsigned long long time = 0;
    DWORD level = 0x55u, flags = 0x55u;
    BOOL got;
    SetLastError(MARK);
    shutdown_get(0);
    shutdown_set(0, 0x100u, 0);
    shutdown_set(1, 0x4FFu, 1);
    shutdown_set(2, 0, 0);
    shutdown_set(3, 0x500u, 0);
    shutdown_set(4, 0x280u, 2);
    shutdown_set(5, 0x3FFu, 0xFFFFFFFFu);
    shutdown_set(6, 0x1000u, 0);
    shutdown_set(7, 0x10000u, 1);
    shutdown_set(8, 0xFFFFFFFFu, 0);
    shutdown_set(9, 0x280u, 0);
    got = GetProcessShutdownParameters(NULL, &flags);
    head("null", 0, (DWORD)got);
    field("flags", flags);
    end();
    got = GetProcessShutdownParameters(&level, NULL);
    head("null", 1, (DWORD)got);
    field("level", level);
    end();
    got = QueryUnbiasedInterruptTime(&time);
    head("unbiased", 0, (DWORD)got);
    field("positive", time != 0);
    end();
    got = QueryUnbiasedInterruptTime(NULL);
    head("unbiased", 1, (DWORD)got);
    end();
    time = GetEnabledXStateFeatures();
    head("xstate", 0, (DWORD)time & 3u);
    end();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysq: start\r\n");
    SetLastError(MARK);
    locales();
    queries();
    every_locale();
    ExitProcess(42);
}
