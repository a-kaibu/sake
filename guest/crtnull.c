/*
 * msvcrt.dll の文字列と数の関数に、NULL と範囲の外の引数を渡したときの答え。
 *
 * 行ごとに新しいスレッドで一度だけ呼ぶ。`行=答え errno` (答えのポインタは NULL なら 0、他は `p`)。例外なら `行 raise=例外の番号` でスレッドを終える。
 * 引数の誤りの知らせ (OutputDebugStringA) は `debug:<文>` と書いて続ける。
 */
#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD code;
    DWORD flags;
    void *next;
    void *address;
    DWORD count;
    DWORD information[15];
} ExceptionRecord;
typedef struct {
    ExceptionRecord *record;
    void *context;
} ExceptionPointers;

IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, long(WINAPI *handler)(ExceptionPointers *));
IMPORT __declspec(noreturn) void WINAPI ExitThread(DWORD code);

IMPORT int _strnicmp(const char *a, const char *b, size_t n);
IMPORT int _strcmpi(const char *a, const char *b);
IMPORT int _memicmp(const void *a, const void *b, size_t n);
IMPORT int _memicmp_l(const void *a, const void *b, size_t n, void *locale);
IMPORT char *_strlwr(char *text);
IMPORT char *_strupr(char *text);
IMPORT char *_strrev(char *text);
IMPORT size_t strnlen(const char *text, size_t n);
IMPORT char *strncat(char *to, const char *from, size_t n);
IMPORT char *_itoa(int value, char *text, int base);
IMPORT char *_ultoa(unsigned long value, char *text, int base);
IMPORT char *_i64toa(long long value, char *text, int base);
IMPORT WCHAR *_itow(int value, WCHAR *text, int base);
IMPORT int _wcsicmp(const WCHAR *a, const WCHAR *b);
IMPORT int _wcsnicmp(const WCHAR *a, const WCHAR *b, size_t n);
IMPORT WCHAR *_wcslwr(WCHAR *text);
IMPORT WCHAR *_wcsupr(WCHAR *text);
IMPORT WCHAR *_wcsdup(const WCHAR *text);
IMPORT size_t wcsnlen(const WCHAR *text, size_t n);
IMPORT WCHAR *wcstok(WCHAR *text, const WCHAR *set);
IMPORT size_t strspn(const char *text, const char *set);
IMPORT size_t strcspn(const char *text, const char *set);
IMPORT char *strpbrk(const char *text, const char *set);
IMPORT size_t wcsspn(const WCHAR *text, const WCHAR *set);
IMPORT size_t wcscspn(const WCHAR *text, const WCHAR *set);
IMPORT WCHAR *wcspbrk(const WCHAR *text, const WCHAR *set);
IMPORT WCHAR *wcsstr(const WCHAR *text, const WCHAR *part);
IMPORT WCHAR *wcsncpy(WCHAR *to, const WCHAR *from, size_t n);
IMPORT long wcstol(const WCHAR *text, WCHAR **end, int base);
IMPORT unsigned long wcstoul(const WCHAR *text, WCHAR **end, int base);
IMPORT long long _wcstoi64(const WCHAR *text, WCHAR **end, int base);
IMPORT int _wtoi(const WCHAR *text);
IMPORT long _wtol(const WCHAR *text);
IMPORT long long _wtoi64(const WCHAR *text);
IMPORT void *bsearch(const void *key, const void *base, size_t count, size_t width, int(__cdecl *compare)(const void *, const void *));

static int pointer;

static DWORD given(const void *got) {
    pointer = got != NULL;
    return 0;
}

static char text[80];
static WCHAR wide[80];
static const WCHAR A[2] = {'a', 0};
static int __cdecl same(const void *a, const void *b) { (void)a; (void)b; return 0; }

#define ROW(name, call) static DWORD name(void) { return (DWORD)(call); }
ROW(stricmp_left, _stricmp(NULL, "a"))
ROW(stricmp_right, _stricmp("a", NULL))
ROW(strcmpi_left, _strcmpi(NULL, "a"))
ROW(strnicmp_zero, _strnicmp(NULL, NULL, 0))
ROW(strnicmp_left, _strnicmp(NULL, "a", 1))
ROW(strnicmp_huge, _strnicmp("a", "a", 0x80000000u))
ROW(memicmp_zero, _memicmp(NULL, NULL, 0))
ROW(memicmp_left, _memicmp(NULL, "a", 1))
ROW(memicmp_l_left, _memicmp_l(NULL, "a", 1, NULL))
ROW(memicmp_huge, _memicmp("a", "b", 0x80000000u))
ROW(strlwr, given(_strlwr(NULL)))
ROW(strupr, given(_strupr(NULL)))
ROW(strrev, given(_strrev(NULL)))
ROW(strdup, given(_strdup(NULL)))
ROW(strnlen_zero, strnlen(NULL, 0))
ROW(strnlen_one, strnlen(NULL, 1))
ROW(strncat_zero, given(strncat(NULL, NULL, 0)))
ROW(strtok_first, given(strtok(NULL, " ")))
ROW(strtok_set, given(strtok(text + 79, NULL)))
ROW(itoa_null, given(_itoa(1, NULL, 10)))
ROW(itoa_one, given(_itoa(1, text, 1)))
ROW(itoa_most, given(_itoa(37, text, 37)))
ROW(itoa_zero, given(_itoa(1, text, 0)))
ROW(ultoa_one, given(_ultoa(1, text, 1)))
ROW(i64toa_one, given(_i64toa(1, text, 1)))
ROW(itow_null, given(_itow(1, NULL, 10)))
ROW(itow_one, given(_itow(1, wide, 1)))
ROW(wcsicmp_left, _wcsicmp(NULL, A))
ROW(wcsnicmp_zero, _wcsnicmp(NULL, NULL, 0))
ROW(wcsnicmp_left, _wcsnicmp(NULL, A, 1))
ROW(wcsnicmp_huge, _wcsnicmp(A, A, 0x80000000u))
ROW(wcslwr, given(_wcslwr(NULL)))
ROW(wcsupr, given(_wcsupr(NULL)))
ROW(wcsdup, given(_wcsdup(NULL)))
ROW(wcsnlen_zero, wcsnlen(NULL, 0))
ROW(wcsnlen_one, wcsnlen(NULL, 1))
ROW(wcstok_first, given(wcstok(NULL, A)))
ROW(wcsncpy_zero, given(wcsncpy(NULL, NULL, 0)))
ROW(wcstol_null, wcstol(NULL, NULL, 10))
ROW(wcstol_base, wcstol(A, NULL, 1))
ROW(wcstoul_null, wcstoul(NULL, NULL, 10))
ROW(wcstoi64_null, _wcstoi64(NULL, NULL, 10))
ROW(wtoi_null, _wtoi(NULL))
ROW(wtol_null, _wtol(NULL))
ROW(wtoi64_null, _wtoi64(NULL))
ROW(atoi_null, atoi(NULL))
ROW(atol_null, atol(NULL))
ROW(atoi64_null, _atoi64(NULL))
ROW(strtol_null, strtol(NULL, NULL, 10))
ROW(strtol_base, strtol("a", NULL, 1))
ROW(strtoul_null, strtoul(NULL, NULL, 10))
ROW(strtoi64_null, _strtoi64(NULL, NULL, 10))
ROW(bsearch_empty, given(bsearch(A, NULL, 0, 4, same)))
ROW(bsearch_base, given(bsearch(A, NULL, 1, 4, same)))
ROW(bsearch_width, given(bsearch(A, A, 1, 0, same)))
ROW(bsearch_key, given(bsearch(NULL, A, 1, 4, same)))
ROW(bsearch_compare, given(bsearch(A, A, 1, 4, NULL)))
ROW(bsearch_none, given(bsearch(A, A, 0, 4, NULL)))
ROW(strspn_set, strspn("", NULL))
ROW(strcspn_set, strcspn("", NULL))
ROW(strpbrk_set, given(strpbrk("", NULL)))
ROW(strstr_set, given(strstr("", NULL)))
ROW(wcsspn_set, wcsspn(wide + 79, NULL))
ROW(wcscspn_set, wcscspn(wide + 79, NULL))
ROW(wcspbrk_set, given(wcspbrk(wide + 79, NULL)))
ROW(wcsstr_set, given(wcsstr(wide + 79, NULL)))
ROW(wcstok_set, given(wcstok(wide + 79, NULL)))
ROW(tolower_100, tolower(0x141))
ROW(toupper_100, toupper(0x161))
ROW(tolower_low, tolower(-191))
ROW(toupper_low, toupper(-159))

typedef struct Case {
    const char *label;
    DWORD (*call)(void);
} Case;

#define NAMED(name) {#name, name}
static const Case CASES[] = {
    NAMED(stricmp_left), NAMED(stricmp_right), NAMED(strcmpi_left), NAMED(strnicmp_zero), NAMED(strnicmp_left), NAMED(strnicmp_huge),
    NAMED(memicmp_zero), NAMED(memicmp_left), NAMED(memicmp_l_left), NAMED(memicmp_huge), NAMED(strlwr), NAMED(strupr), NAMED(strrev),
    NAMED(strdup), NAMED(strnlen_zero), NAMED(strnlen_one), NAMED(strncat_zero), NAMED(strtok_first), NAMED(strtok_set), NAMED(itoa_null),
    NAMED(itoa_one), NAMED(itoa_most), NAMED(itoa_zero), NAMED(ultoa_one), NAMED(i64toa_one), NAMED(itow_null), NAMED(itow_one),
    NAMED(wcsicmp_left), NAMED(wcsnicmp_zero), NAMED(wcsnicmp_left), NAMED(wcsnicmp_huge), NAMED(wcslwr), NAMED(wcsupr), NAMED(wcsdup), NAMED(wcsnlen_zero),
    NAMED(wcsnlen_one), NAMED(wcstok_first), NAMED(wcsncpy_zero), NAMED(wcstol_null), NAMED(wcstol_base), NAMED(wcstoul_null),
    NAMED(wcstoi64_null), NAMED(wtoi_null), NAMED(wtol_null), NAMED(wtoi64_null), NAMED(atoi_null), NAMED(atol_null), NAMED(atoi64_null), NAMED(strtol_null), NAMED(strtol_base), NAMED(strtoul_null), NAMED(strtoi64_null), NAMED(bsearch_empty),
    NAMED(bsearch_base), NAMED(bsearch_width), NAMED(bsearch_key), NAMED(bsearch_compare), NAMED(bsearch_none),
    NAMED(strspn_set), NAMED(strcspn_set), NAMED(strpbrk_set), NAMED(strstr_set), NAMED(wcsspn_set), NAMED(wcscspn_set), NAMED(wcspbrk_set), NAMED(wcsstr_set), NAMED(wcstok_set),
    NAMED(tolower_100), NAMED(toupper_100), NAMED(tolower_low), NAMED(toupper_low),
};

static long WINAPI raised(ExceptionPointers *pointers) {
    if (pointers->record->code == 0x40010006u) {
        const char *message = (const char *)pointers->record->information[1];
        add_text(" debug:");
        for (; *message != 0; message++) {
            add(*message == '\n' ? '/' : *message);
        }
        return 0;
    }
    add_text(" raise=");
    add_number(pointers->record->code);
    finish();
    ExitThread(1);
}

static DWORD WINAPI worker(LPVOID argument) {
    const Case *row_case = argument;
    DWORD got;
    add_text(row_case->label);
    *_errno() = 99;
    SetLastError(MARK);
    pointer = 0;
    got = row_case->call();
    {
        DWORD error = GetLastError();
        add('=');
        if (pointer) {
            add('p');
        } else {
            add_number(got);
        }
        add_error(error);
    }
    if (*_errno() != 99) {
        add_text(" errno ");
        add_number((DWORD)*_errno());
    }
    finish();
    return 0;
}

void entry(void) {
    DWORD at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtnull: start\r\n");
    AddVectoredExceptionHandler(1, raised);
    for (at = 0; at < sizeof(CASES) / sizeof(CASES[0]); at++) {
        HANDLE thread = CreateThread(NULL, 0, worker, (void *)&CASES[at], 0, NULL);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        CloseHandle(thread);
    }
    put("crtnull: end\r\n");
    ExitProcess(42);
}
