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

static void text(const WCHAR16 *wide) {
    char narrow[100];
    DWORD i;
    for (i = 0; i < 99 && wide[i] != 0 && wide[i] != 0x5555; i++) {
        narrow[i] = wide[i] < 128 ? (char)wide[i] : '?';
    }
    narrow[i] = 0;
    put(" text=");
    put(narrow);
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
    ExitProcess(42);
}
