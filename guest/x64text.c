/*
 * x64 から文字列・地域・コンソール・環境の W 関数を呼ぶ縦断シナリオ。どれも引数の番地と大きさの幅が違うだけで、構造の形は 32 ビットと同じ。
 *
 * コンソールの関数は失敗と最後のエラーを書く。読み書きの失敗の理由は標準出力のつなぎ先 (ファイルかパイプか) で変わるので、読み書きは
 * NULL のハンドルで呼ぶ (guest/conhandle.golden)。機械の設定で変わる値 (地域、コードページ、時間帯) は、
 * 互いの関係か、決めた地域の値だけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long QWORD;

typedef struct {
    DWORD max_size;
    unsigned char default_char[2];
    unsigned char lead[12];
} CPINFO;

IMPORT BOOL WINAPI GetConsoleMode(HANDLE console, DWORD *mode);
IMPORT BOOL WINAPI SetConsoleMode(HANDLE console, DWORD mode);
IMPORT BOOL WINAPI GetConsoleScreenBufferInfo(HANDLE console, void *info);
IMPORT BOOL WINAPI WriteConsoleW(HANDLE console, const WCHAR *text, DWORD count, DWORD *written, void *reserved);
IMPORT BOOL WINAPI ReadConsoleW(HANDLE console, WCHAR *text, DWORD count, DWORD *read, void *control);
IMPORT BOOL WINAPI SetConsoleCtrlHandler(void *handler, BOOL add);
IMPORT BOOL WINAPI SetStdHandle(DWORD which, HANDLE handle);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);
IMPORT void WINAPI OutputDebugStringA(const char *text);
IMPORT void WINAPI OutputDebugStringW(const WCHAR *text);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *from, int count, WCHAR *to, int size);
IMPORT BOOL WINAPI GetStringTypeW(DWORD type, const WCHAR *text, int count, unsigned short *types);
IMPORT BOOL WINAPI GetStringTypeExW(DWORD locale, DWORD type, const WCHAR *text, int count, unsigned short *types);
IMPORT BOOL WINAPI GetStringTypeExA(DWORD locale, DWORD type, const char *text, int count, unsigned short *types);
IMPORT int WINAPI CompareStringW(DWORD locale, DWORD flags, const WCHAR *first, int first_count, const WCHAR *second, int second_count);
IMPORT WCHAR *WINAPI lstrcpynW(WCHAR *to, const WCHAR *from, int count);
IMPORT BOOL WINAPI GetCPInfo(DWORD page, CPINFO *info);
IMPORT BOOL WINAPI IsValidCodePage(DWORD page);
IMPORT BOOL WINAPI IsValidLocale(DWORD locale, DWORD flags);
IMPORT int WINAPI GetLocaleInfoW(DWORD locale, DWORD type, WCHAR *text, int size);
IMPORT int WINAPI GetDateFormatW(DWORD locale, DWORD flags, const SYSTEMTIME *time, const WCHAR *format, WCHAR *text, int size);
IMPORT int WINAPI GetTimeFormatW(DWORD locale, DWORD flags, const SYSTEMTIME *time, const WCHAR *format, WCHAR *text, int size);
IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD message, DWORD language, void *buffer, DWORD size, void *arguments);
IMPORT HANDLE WINAPI LocalFree(HANDLE memory);
IMPORT WCHAR *WINAPI GetEnvironmentStringsW(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsW(WCHAR *block);
IMPORT BOOL WINAPI IsProcessorFeaturePresent(DWORD feature);
IMPORT int WINAPI LCMapStringEx(const WCHAR *locale, DWORD flags, const WCHAR *from, int count, WCHAR *to, int size, void *version, void *reserved, QWORD handle);
IMPORT void WINAPI InitializeSListHead(QWORD *header);
IMPORT void *WINAPI SetUnhandledExceptionFilter(void *filter);
IMPORT void *WINAPI EncodePointer(void *pointer);
IMPORT void *WINAPI DecodePointer(void *pointer);
IMPORT void WINAPI GetSystemInfo(void *info);
IMPORT HANDLE WINAPI LoadLibraryExW(const WCHAR *name, HANDLE file, DWORD flags);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT BOOL WINAPI GetFileAttributesExW(const WCHAR *name, DWORD level, void *data);

#define MARK 1234u
#define ENGLISH 0x409u

static void put_wide(const WCHAR *text) {
    char narrow[128];
    DWORD i;
    for (i = 0; text[i] != 0 && i + 1 < sizeof narrow; i++) {
        narrow[i] = text[i] < 0x80 ? (char)text[i] : '?';
    }
    narrow[i] = 0;
    put(narrow);
}

/* 呼んだ直後の答えと最後のエラー。 */
static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void text_answer(const char *name, int count, const WCHAR *text) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)count);
    put(" error=");
    put_hex(error);
    put(" [");
    if (count > 0) {
        put_wide(text);
    }
    put("]\r\n");
    SetLastError(MARK);
}

static void console(void) {
    static WCHAR text[8];
    static unsigned char info[32];
    DWORD mode = 0, count = 0;
    SetLastError(MARK);
    answer("console.mode", (DWORD)GetConsoleMode(out, &mode));
    answer("console.setmode", (DWORD)SetConsoleMode(out, 3));
    answer("console.screen", (DWORD)GetConsoleScreenBufferInfo(out, info));
    answer("console.write", (DWORD)WriteConsoleW(NULL, L"x", 1, &count, NULL));
    answer("console.read", (DWORD)ReadConsoleW(NULL, text, 8, &count, NULL));
    answer("console.ctrl", (DWORD)SetConsoleCtrlHandler(NULL, TRUE));
    answer("std.set", (DWORD)SetStdHandle(STD_ERROR_HANDLE, out));
    answer("std.same", GetStdHandle(STD_ERROR_HANDLE) == out);
    SetErrorMode(1);
    answer("errormode", SetErrorMode(0));
    OutputDebugStringA("x64text");
    OutputDebugStringW(L"x64text");
    answer("feature.sse2", (DWORD)IsProcessorFeaturePresent(10));
}

/* 渡した文への差し込み: DWORD_PTR の配列と va_list は一語が 8 バイトで、数は下の 32 ビット。 */
static void inserted(void) {
    static WCHAR text[128];
    static QWORD args[3];
    char *list = (char *)args;
    int count;
    args[0] = (QWORD)L"name";
    args[1] = 0x100000007ull;
    args[2] = 0xfffffff0ull;
    count = (int)FormatMessageW(0x2400, L"%1 %2!u! %3!d!", 0, 0, text, 128, args);
    text_answer("insert.array", count, text);
    count = (int)FormatMessageW(0x400, L"%1|%3!x!", 0, 0, text, 128, &list);
    text_answer("insert.list", count, text);
    line("insert.advanced", (DWORD)(list - (char *)args));
}

static void strings(void) {
    static WCHAR text[128];
    static unsigned short types[8];
    static CPINFO info;
    static const SYSTEMTIME time = {2026, 3, 0, 9, 13, 5, 7, 0};
    int count, i;
    count = LCMapStringW(ENGLISH, 0x200, L"MixEd 1x", -1, text, 128);
    text_answer("map.upper", count, text);
    answer("types", (DWORD)GetStringTypeW(1, L"aA1 ", 4, types));
    for (i = 0; i < 4; i++) {
        line("type", types[i]);
    }
    answer("cp.valid", (DWORD)IsValidCodePage(65001));
    answer("cp.invalid", (DWORD)IsValidCodePage(12345));
    answer("cp.info", (DWORD)GetCPInfo(1252, &info));
    line("cp.max", info.max_size);
    answer("locale.valid", (DWORD)IsValidLocale(ENGLISH, 1));
    count = GetLocaleInfoW(ENGLISH, 0x1001, text, 128);
    text_answer("locale.language", count, text);
    count = GetDateFormatW(ENGLISH, 0, &time, L"yyyy-MM-dd dddd", text, 128);
    text_answer("date", count, text);
    count = GetTimeFormatW(ENGLISH, 0, &time, L"HH:mm:ss", text, 128);
    text_answer("time", count, text);
    count = LCMapStringEx(L"en-US", 0x200, L"next", -1, text, 128, NULL, NULL, 0);
    text_answer("map.ex", count, text);
    count = (int)FormatMessageW(0x1200, NULL, 2, ENGLISH, text, 128, NULL);
    text_answer("message", count, text);
    inserted();
}

/* 語の比べ方・長さを限った写し・地域を取る文字の種類。 */
static void words(void) {
    static const DWORD locales[] = {0x400, 0x800, 0x409, 0x411, 0x7f};
    static unsigned short types[8];
    static WCHAR room[8];
    DWORD i;
    SetLastError(MARK);
    for (i = 0; i < sizeof(locales) / sizeof(locales[0]); i++) {
        answer("compare.less", (DWORD)CompareStringW(locales[i], 0, L"apple", -1, L"Banana", -1));
        answer("compare.case", (DWORD)CompareStringW(locales[i], 0, L"abc", -1, L"ABC", -1));
        answer("compare.ignore", (DWORD)CompareStringW(locales[i], 1, L"abc", -1, L"ABC", -1));
        answer("compare.hyphen", (DWORD)CompareStringW(locales[i], 0, L"co-op", -1, L"coop", -1));
        answer("compare.string", (DWORD)CompareStringW(locales[i], 0x1000, L"co-op", -1, L"coop", -1));
    }
    answer("compare.counted", (DWORD)CompareStringW(0x400, 0, L"abcX", 3, L"abcY", 3));
    answer("compare.empty", (DWORD)CompareStringW(0x400, 0, L"a", 0, L"", -1));
    answer("compare.null", (DWORD)CompareStringW(0x400, 0, NULL, -1, L"a", -1));
    answer("compare.flags", (DWORD)CompareStringW(0x400, 0x80000000u, L"a", -1, L"a", -1));
    for (i = 0; i < 8; i++) {
        room[i] = L'.';
    }
    room[7] = 0;
    line("copy.zero", lstrcpynW(room, L"abcdef", 0) == room);
    text_answer("copy.zero", 7, room);
    line("copy.one", lstrcpynW(room, L"abcdef", 1) == room);
    put_wide(room);
    put("\r\n");
    line("copy.cut", lstrcpynW(room, L"abcdef", 4) == room);
    put_wide(room);
    put("\r\n");
    line("copy.fit", lstrcpynW(room, L"ab", 7) == room);
    put_wide(room);
    put("\r\n");
    line("copy.null", lstrcpynW(room, NULL, 4) == NULL);
    answer("types.ex", (DWORD)GetStringTypeExW(0x400, 1, L"aZ1 ", 4, types));
    for (i = 0; i < 4; i++) {
        line("type", types[i]);
    }
    answer("types.ex.ja", (DWORD)GetStringTypeExW(0x411, 4, L"a\x3042\x30a2 ", 4, types));
    for (i = 0; i < 4; i++) {
        line("type", types[i]);
    }
    answer("types.exa", (DWORD)GetStringTypeExA(0x409, 1, "aZ1 ", 4, types));
    for (i = 0; i < 4; i++) {
        line("type", types[i]);
    }
}

static void environment(void) {
    WCHAR *block, *allocated = NULL;
    DWORD count;
    block = GetEnvironmentStringsW();
    answer("environment", block != NULL);
    answer("environment.free", (DWORD)FreeEnvironmentStringsW(block));
    count = FormatMessageW(0x1300, NULL, 5, ENGLISH, &allocated, 0, NULL);
    text_answer("message.allocated", (int)count, allocated);
    answer("local.free", LocalFree(allocated) == NULL);
}

typedef struct {
    unsigned short architecture, reserved;
    DWORD page;
    QWORD minimum, maximum, mask;
    DWORD count, type, granularity;
    unsigned short level, revision;
} SYSTEM_INFO;
_Static_assert(sizeof(SYSTEM_INFO) == 48, "x64 の SYSTEM_INFO の大きさ");

typedef int(WINAPI *POLICY)(HANDLE token, DWORD *policy);
static POLICY AppPolicyGetProcessTerminationMethod;

static int WINAPI filter(void *pointers) {
    (void)pointers;
    return 0;
}

/* C の実行時が起動で呼ぶ関数。 */
static void startup(void) {
    static QWORD header[2] = {~0ull, ~0ull};
    static SYSTEM_INFO info;
    static DWORD data[9];
    DWORD policy = 9, i, bits = 0;
    void *encoded;
    InitializeSListHead(header);
    line("slist", header[0] == 0 && header[1] == 0);
    SetUnhandledExceptionFilter((void *)filter);
    line("filter.previous", SetUnhandledExceptionFilter(NULL) == (void *)filter);
    encoded = EncodePointer(header);
    line("pointer.encoded", encoded != header);
    line("pointer.decoded", DecodePointer(encoded) == header);
    GetSystemInfo(&info);
    for (i = 0; i < 64; i++) {
        bits += (DWORD)(info.mask >> i) & 1;
    }
    line("info.architecture", info.architecture);
    line("info.page", info.page);
    line("info.minimum", (DWORD)info.minimum);
    line("info.maximum.high", (DWORD)(info.maximum >> 32));
    line("info.maximum.low", (DWORD)info.maximum);
    line("info.processors", bits == info.count);
    line("info.type", info.type);
    line("info.granularity", info.granularity);
    /* C の実行時は、この関数を API セットの名前で読んだ DLL から引く。 */
    AppPolicyGetProcessTerminationMethod = (POLICY)GetProcAddress(LoadLibraryExW(L"api-ms-win-appmodel-runtime-l1-1-2", NULL, 0x800), "AppPolicyGetProcessTerminationMethod");
    SetLastError(MARK);
    answer("policy", (DWORD)AppPolicyGetProcessTerminationMethod((HANDLE)-6, &policy));
    line("policy.value", policy);
    answer("colon", (DWORD)GetFileAttributesExW(L":memory:", 0, data));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64text: start\r\n");
    console();
    strings();
    environment();
    words();
    startup();
    put("x64text: end\r\n");
    ExitProcess(42);
}
