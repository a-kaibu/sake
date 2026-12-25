/*
 * msvcrt.dll の _fsopen と _wfsopen の共有の指定。
 *
 * 一行は `札=答え errno N` (errno は変わった時だけ)。答えは 3 桁で、流れが開けたか・開いている間に別の読みの口が開けるか・
 * 書きの口が開けるか (各 1 か 0)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

typedef unsigned short WCHAR;

IMPORT FILE *_fsopen(const char *name, const char *mode, int shflag);
IMPORT FILE *_wfsopen(const WCHAR *name, const WCHAR *mode, int shflag);
IMPORT HANDLE WINAPI CreateFileA(const char *, DWORD, DWORD, void *, DWORD, DWORD, HANDLE);
IMPORT BOOL WINAPI CloseHandle(HANDLE);

static DWORD other(DWORD access) {
    HANDLE handle = CreateFileA("crtfsopen.tmp", access, 3, NULL, 3, 0x80, NULL);
    if (handle == (HANDLE)-1) {
        return 0;
    }
    CloseHandle(handle);
    return 1;
}

static DWORD seen(FILE *stream) {
    DWORD answer;
    if (stream == NULL) {
        return 0;
    }
    answer = 100 + 10 * other(0x80000000u) + other(0x40000000u);
    fclose(stream);
    return answer;
}

static DWORD narrow(const char *name, const char *mode, int shflag) {
    fclose(fopen("crtfsopen.tmp", "w"));
    return seen(_fsopen(name, mode, shflag));
}

static DWORD narrow_fopen(const char *name, const char *mode) {
    fclose(fopen("crtfsopen.tmp", "w"));
    return seen(fopen(name, mode));
}

static DWORD wide(const WCHAR *name, const WCHAR *mode, int shflag) {
    fclose(fopen("crtfsopen.tmp", "w"));
    return seen(_wfsopen(name, mode, shflag));
}

#define NAME "crtfsopen.tmp"
#define WIDE L"crtfsopen.tmp"

ROW(n_r10, narrow(NAME, "r", 0x10))
ROW(n_r20, narrow(NAME, "r", 0x20))
ROW(n_r30, narrow(NAME, "r", 0x30))
ROW(n_r40, narrow(NAME, "r", 0x40))
ROW(n_w10, narrow(NAME, "w", 0x10))
ROW(n_w20, narrow(NAME, "w", 0x20))
ROW(n_w30, narrow(NAME, "w", 0x30))
ROW(n_w40, narrow(NAME, "w", 0x40))
ROW(n_a10, narrow(NAME, "a+", 0x10))
ROW(n_a20, narrow(NAME, "a+", 0x20))
ROW(n_a30, narrow(NAME, "a+", 0x30))
ROW(n_a40, narrow(NAME, "a+", 0x40))
ROW(n_bad_0, narrow(NAME, "r", 0))
ROW(n_bad_1, narrow(NAME, "r", 1))
ROW(n_bad_0x11, narrow(NAME, "r", 0x11))
ROW(n_bad_0x50, narrow(NAME, "r", 0x50))
ROW(n_bad_0x60, narrow(NAME, "r", 0x60))
ROW(n_bad_0x80, narrow(NAME, "r", 0x80))
ROW(n_bad_m1, narrow(NAME, "r", -1))
ROW(n_bad_0x140, narrow(NAME, "r", 0x140))
ROW(n_mode_null, narrow(NAME, NULL, 0x40))
ROW(n_mode_empty, narrow(NAME, "", 0x40))
ROW(n_mode_bad, narrow(NAME, "q", 0x40))
ROW(n_name_null, narrow(NULL, "r", 0x40))
ROW(n_name_empty, narrow("", "r", 0x40))
ROW(n_missing, narrow("crtfsopen.none", "r", 0x40))
ROW(n_both_bad, narrow(NAME, "q", 0))
ROW(n_null_bad, narrow(NULL, NULL, 0))
ROW(n_missing_bad, narrow("crtfsopen.none", "r", 0))
ROW(w_r10, wide(WIDE, L"r", 0x10))
ROW(w_r20, wide(WIDE, L"r", 0x20))
ROW(w_w30, wide(WIDE, L"w", 0x30))
ROW(w_a40, wide(WIDE, L"a+b", 0x40))
ROW(w_mode_null, wide(WIDE, NULL, 0x40))
ROW(w_mode_empty, wide(WIDE, L"", 0x40))
ROW(w_mode_wide, wide(WIDE, L"r\x0162", 0x40))
ROW(w_mode_high, wide(WIDE, L"\x0172", 0x40))
ROW(w_name_null, wide(NULL, L"r", 0x40))
ROW(w_name_empty, wide(L"", L"r", 0x40))
ROW(w_missing, wide(L"crtfsopen.none", L"r", 0x40))
ROW(w_bad, wide(WIDE, L"r", 0))
ROW(n_sec_w, narrow(NAME, "w", 0x80))
ROW(n_sec_rp, narrow(NAME, "r+", 0x80))
ROW(n_sec_a, narrow(NAME, "ab", 0x80))
ROW(f_null_null, narrow_fopen(NULL, NULL))
ROW(f_null_mode, narrow_fopen(NAME, NULL))
ROW(f_name_null, narrow_fopen(NULL, "r"))
ROW(f_name_empty, narrow_fopen("", "r"))
ROW(f_empty_bad, narrow_fopen("", "q"))
ROW(f_null_bad, narrow_fopen(NULL, "q"))
ROW(n_empty_bad, narrow("", "q", 0x40))
ROW(f_both_empty, narrow_fopen("", ""))
ROW(f_null_empty, narrow_fopen(NULL, ""))

static const Case CASES[] = {
    NAMED(n_r10),
    NAMED(n_r20),
    NAMED(n_r30),
    NAMED(n_r40),
    NAMED(n_w10),
    NAMED(n_w20),
    NAMED(n_w30),
    NAMED(n_w40),
    NAMED(n_a10),
    NAMED(n_a20),
    NAMED(n_a30),
    NAMED(n_a40),
    NAMED(n_bad_0),
    NAMED(n_bad_1),
    NAMED(n_bad_0x11),
    NAMED(n_bad_0x50),
    NAMED(n_bad_0x60),
    NAMED(n_bad_0x80),
    NAMED(n_bad_m1),
    NAMED(n_bad_0x140),
    NAMED(n_mode_null),
    NAMED(n_mode_empty),
    NAMED(n_mode_bad),
    NAMED(n_name_null),
    NAMED(n_name_empty),
    NAMED(n_missing),
    NAMED(n_both_bad),
    NAMED(n_null_bad),
    NAMED(n_missing_bad),
    NAMED(w_r10),
    NAMED(w_r20),
    NAMED(w_w30),
    NAMED(w_a40),
    NAMED(w_mode_null),
    NAMED(w_mode_empty),
    NAMED(w_mode_wide),
    NAMED(w_mode_high),
    NAMED(w_name_null),
    NAMED(w_name_empty),
    NAMED(w_missing),
    NAMED(w_bad),
    NAMED(n_sec_w),
    NAMED(n_sec_rp),
    NAMED(n_sec_a),
    NAMED(f_null_null),
    NAMED(f_null_mode),
    NAMED(f_name_null),
    NAMED(f_name_empty),
    NAMED(f_empty_bad),
    NAMED(f_null_bad),
    NAMED(n_empty_bad),
    NAMED(f_both_empty),
    NAMED(f_null_empty),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtfsopen: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crtfsopen: end\r\n");
    ExitProcess(42);
}
