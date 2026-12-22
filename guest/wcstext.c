/*
 * msvcrt.dll の 16 ビットの単位の文字列の関数。書き方は guest/textgrid.h と同じ。
 */
#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT size_t wcsspn(const WCHAR *text, const WCHAR *set);
IMPORT size_t wcscspn(const WCHAR *text, const WCHAR *set);
IMPORT WCHAR *wcspbrk(const WCHAR *text, const WCHAR *set);
IMPORT WCHAR *wcsstr(const WCHAR *text, const WCHAR *part);
IMPORT WCHAR *wcschr(const WCHAR *text, WCHAR unit);
IMPORT WCHAR *wcsrchr(const WCHAR *text, WCHAR unit);
IMPORT int wcscmp(const WCHAR *a, const WCHAR *b);
IMPORT int _wcsicmp(const WCHAR *a, const WCHAR *b);
IMPORT int wcsncmp(const WCHAR *a, const WCHAR *b, size_t n);
IMPORT int _wcsnicmp(const WCHAR *a, const WCHAR *b, size_t n);
IMPORT WCHAR *wcscat(WCHAR *to, const WCHAR *from);
IMPORT WCHAR *wcscpy(WCHAR *to, const WCHAR *from);
IMPORT WCHAR *wcsncat(WCHAR *to, const WCHAR *from, size_t n);
IMPORT WCHAR *wcsncpy(WCHAR *to, const WCHAR *from, size_t n);
IMPORT size_t wcsnlen(const WCHAR *text, size_t n);
IMPORT WCHAR *wcstok(WCHAR *text, const WCHAR *set);
IMPORT WCHAR *_wcslwr(WCHAR *text);
IMPORT WCHAR *_wcsupr(WCHAR *text);
IMPORT WCHAR *_wcsdup(const WCHAR *text);

#define UNIT WCHAR
#define HIGH ((WCHAR)0x3042)
#define SPN wcsspn
#define CSPN wcscspn
#define PBRK wcspbrk
#define STR wcsstr
#define CHR wcschr
#define RCHR wcsrchr
#define CMP wcscmp
#define ICMP _wcsicmp
#define NCMP wcsncmp
#define NICMP _wcsnicmp
#define CAT wcscat
#define CPY wcscpy
#define NCAT wcsncat
#define NCPY wcsncpy
#define NLEN wcsnlen
#define TOK wcstok
#define LWR _wcslwr
#define UPR _wcsupr
#define DUP _wcsdup
#include "textgrid.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wcstext: start\r\n");
    text_grid();
    put("wcstext: end\r\n");
    ExitProcess(42);
}
