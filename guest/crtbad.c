/*
 * msvcrt.dll の流れ・書式・時刻・合図・割り当てなどの関数に、NULL と範囲の外の引数を渡したときの答え。
 * 行の形は crtcase.h。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

IMPORT int _read(int fd, void *buffer, unsigned int count);
IMPORT int _mkdir(const char *path);
IMPORT int remove(const char *path);
IMPORT int *gmtime(const long *timer);
IMPORT int *localtime(const long *timer);

int _fltused = 0;

static char text[80];
/* gmtime の受け取る最も早い時刻の前後。 */
static const long LOW = -43201;
static const long EDGE = -43200;
/* 文字列の流れの印 (_IOSTRG) と、書く印・読む印。 */
#define STRING_WRITE 0x42
#define STRING_READ 0x41
static int __cdecl same(const void *a, const void *b) { (void)a; (void)b; return 0; }

ROW(fopen_name, given(fopen(NULL, "r")))
ROW(fopen_mode, given(fopen("crtbad.none", NULL)))
ROW(fopen_letter, given(fopen("crtbad.none", "x")))
ROW(fopen_empty, given(fopen("crtbad.none", "")))
ROW(fopen_missing, given(fopen("crtbad.none", "r")))
/* 開き方の字の並び。読めれば、無いファイルの errno になる。 */
ROW(mode_0, given(fopen("crtbad.none", "rx")))
ROW(mode_1, given(fopen("crtbad.none", "r ")))
ROW(mode_2, given(fopen("crtbad.none", "r b")))
ROW(mode_3, given(fopen("crtbad.none", " r")))
ROW(mode_4, given(fopen("crtbad.none", "rb ")))
ROW(mode_5, given(fopen("crtbad.none", "rbb")))
ROW(mode_6, given(fopen("crtbad.none", "rtb")))
ROW(mode_7, given(fopen("crtbad.none", "r++")))
ROW(mode_8, given(fopen("crtbad.none", "r+b")))
ROW(mode_9, given(fopen("crtbad.none", "r+b+")))
ROW(mode_10, given(fopen("crtbad.none", "rc")))
ROW(mode_11, given(fopen("crtbad.none", "rcc")))
ROW(mode_12, given(fopen("crtbad.none", "rcn")))
ROW(mode_13, given(fopen("crtbad.none", "rn+")))
ROW(mode_14, given(fopen("crtbad.none", "rN")))
ROW(mode_15, given(fopen("crtbad.none", "rS")))
ROW(mode_16, given(fopen("crtbad.none", "rR")))
ROW(mode_17, given(fopen("crtbad.none", "rSR")))
ROW(mode_18, given(fopen("crtbad.none", "rSS")))
ROW(mode_19, given(fopen("crtbad.none", "rT")))
ROW(mode_21, given(fopen("crtbad.none", "rTT")))
ROW(mode_23, given(fopen("crtbad.none", "rt,ccs=UTF-8")))
ROW(mode_24, given(fopen("crtbad.none", "rt, ccs=UTF-8")))
ROW(mode_25, given(fopen("crtbad.none", "rt,ccs=UNICODE")))
ROW(mode_26, given(fopen("crtbad.none", "r,ccs=NONE")))
ROW(mode_27, given(fopen("crtbad.none", "r,css=UTF-8")))
ROW(mode_28, given(fopen("crtbad.none", "r,")))
ROW(mode_29, given(fopen("crtbad.none", "R")))
ROW(mode_30, given(fopen("crtbad.none", "rw")))
ROW(freopen_name, given(freopen(NULL, "r", stdin)))
ROW(fdopen_minus, given(_fdopen(-1, "r")))
ROW(fdopen_closed, given(_fdopen(7, "r")))
ROW(fdopen_mode, given(_fdopen(0, "x")))
ROW(fdopen_null, given(_fdopen(0, NULL)))
ROW(fclose_null, fclose(NULL))
ROW(fclose_free, fclose(&_iob[9]))
ROW(ferror_null, ferror(NULL))
ROW(fgetc_null, fgetc(NULL))
ROW(fgetc_free, fgetc(&_iob[9]))
ROW(fgetc_write, fgetc(stdout))
ROW(getc_null, getc(NULL))
ROW(fgets_text, given(fgets(NULL, 4, stdin)))
ROW(fgets_none, given(fgets(NULL, 0, stdin)))
ROW(fgets_zero, given(fgets(text, 0, stdin)))
ROW(fgets_minus, given(fgets(text, -1, stdin)))
ROW(fgets_stream, given(fgets(text, 4, NULL)))
ROW(fputc_null, fputc('a', NULL))
ROW(fputc_free, fputc('a', &_iob[9]))
ROW(fputc_read, fputc('a', stdin))
ROW(fputc_string, (_iob[10]._flag = STRING_WRITE, fputc('a', &_iob[10])))
ROW(fgetc_string, (_iob[11]._flag = STRING_READ, fgetc(&_iob[11])))
ROW(fputs_text, fputs(NULL, stdout))
ROW(fputs_stream, fputs("a", NULL))
ROW(fread_zero, fread(NULL, 0, 4, stdin))
ROW(fread_none, fread(NULL, 4, 0, stdin))
ROW(fread_text, fread(NULL, 1, 1, stdin))
ROW(fread_stream, fread(text, 1, 1, NULL))
ROW(fread_free, fread(text, 1, 1, &_iob[9]))
ROW(fread_huge, fread(text, 0x10000, 0x10000, stdin))
ROW(fwrite_zero, fwrite(NULL, 0, 4, stdout))
ROW(fwrite_none, fwrite(NULL, 4, 0, stdout))
ROW(fwrite_text, fwrite(NULL, 1, 1, stdout))
ROW(fwrite_stream, fwrite("a", 1, 1, NULL))
ROW(fwrite_free, fwrite("a", 1, 1, &_iob[9]))
ROW(fwrite_huge, fwrite("a", 0x10000, 0x10000, stdout))
ROW(fseek_null, fseek(NULL, 0, 0))
ROW(fseek_origin, fseek(stdin, 0, 3))
ROW(fseek_minus, fseek(stdin, 0, -1))
ROW(fseek_free, fseek(&_iob[9], 0, 0))
ROW(ftell_null, ftell(NULL))
ROW(ungetc_null, ungetc('a', NULL))
ROW(ungetc_eof, ungetc(EOF, stdin))
ROW(ungetc_both, ungetc(EOF, NULL))
ROW(ungetc_write, ungetc('a', stdout))
ROW(setvbuf_null, setvbuf(NULL, NULL, _IONBF, 0))
ROW(setvbuf_mode, setvbuf(stdin, NULL, 3, 16))
ROW(setvbuf_zero, setvbuf(stdin, NULL, _IOFBF, 0))
ROW(setvbuf_one, setvbuf(stdin, NULL, _IOFBF, 1))
ROW(setvbuf_huge, setvbuf(stdin, NULL, _IOFBF, 0x80000000u))
ROW(fileno_null, _fileno(NULL))
ROW(setmode_fd, _setmode(-1, _O_TEXT))
ROW(setmode_closed, _setmode(7, _O_TEXT))
ROW(setmode_mode, _setmode(0, 1))
ROW(setmode_zero, _setmode(0, 0))
ROW(read_fd, _read(-1, text, 1))
ROW(read_closed, _read(7, text, 1))
ROW(read_text, _read(0, NULL, 1))
ROW(read_huge, _read(0, text, 0x80000000u))
ROW(printf_null, printf(NULL))
ROW(printf_n, printf("%n", &pointer))
ROW(fprintf_stream, fprintf(NULL, "a"))
ROW(fprintf_format, fprintf(stdout, NULL))
ROW(fprintf_read, fprintf(stdin, "a"))
ROW(sprintf_text, sprintf(NULL, "a"))
ROW(sprintf_format, sprintf(text, NULL))
ROW(sprintf_n, sprintf(text, "%n", &pointer))
ROW(vsprintf_text, vsprintf(NULL, "a", NULL))
ROW(qsort_empty, (qsort(NULL, 0, 4, same), 0))
ROW(qsort_base, (qsort(NULL, 1, 4, same), 0))
ROW(qsort_width, (qsort(text, 1, 0, same), 0))
ROW(qsort_compare, (qsort(text, 1, 4, NULL), 0))
ROW(qsort_none, (qsort(text, 0, 4, NULL), 0))
ROW(getenv_null, given(getenv(NULL)))
ROW(gmtime_null, given(gmtime(NULL)))
ROW(gmtime_low, given(gmtime(&LOW)))
ROW(gmtime_edge, given(gmtime(&EDGE)))
ROW(localtime_null, given(localtime(NULL)))
ROW(localtime_low, given(localtime(&LOW)))
ROW(signal_odd, (DWORD)signal(99, SIG_DFL))
ROW(signal_segv, (DWORD)signal(SIGSEGV, SIG_DFL))
ROW(signal_one, (DWORD)signal(1, SIG_DFL))
ROW(raise_odd, raise(99))
ROW(raise_one, raise(1))
ROW(setlocale_low, given(setlocale(-1, NULL)))
ROW(setlocale_high, given(setlocale(6, NULL)))
ROW(setmbcp_odd, _setmbcp(12345))
ROW(strtod_null, (DWORD)strtod(NULL, NULL))
ROW(atof_null, (DWORD)atof(NULL))
ROW(beginthreadex_null, (DWORD)_beginthreadex(NULL, 0, NULL, NULL, 0, NULL))
ROW(onexit_null, given((const void *)_onexit(NULL)))
ROW(atexit_null, atexit(NULL))
ROW(mkdir_null, _mkdir(NULL))
ROW(mkdir_empty, _mkdir(""))
ROW(remove_null, remove(NULL))
ROW(remove_empty, remove(""))
ROW(remove_missing, remove("crtbad.none"))
ROW(free_null, (free(NULL), 0))
ROW(realloc_null, given(realloc(NULL, 0)))
ROW(malloc_huge, given(malloc(0xFFFFFFFFu)))
ROW(calloc_huge, given(calloc(0x10000, 0x10000)))
ROW(calloc_most, given(calloc(0xFFFFFFFFu, 1)))
ROW(realloc_huge, given(realloc(NULL, 0xFFFFFFFFu)))
ROW(strerror_low, given(strerror(-1)))
ROW(strerror_high, given(strerror(1000)))

static const Case CASES[] = {
    NAMED(fopen_name), NAMED(fopen_mode), NAMED(fopen_letter), NAMED(fopen_empty), NAMED(fopen_missing), NAMED(freopen_name),
    NAMED(fdopen_minus), NAMED(fdopen_closed), NAMED(fdopen_mode), NAMED(fdopen_null), NAMED(fclose_null), NAMED(fclose_free),
    NAMED(ferror_null), NAMED(fgetc_null), NAMED(fgetc_free), NAMED(fgetc_write), NAMED(getc_null), NAMED(fgets_text),
    NAMED(fgets_none), NAMED(fgets_zero), NAMED(fgets_minus), NAMED(fgets_stream), NAMED(fputc_null), NAMED(fputc_free),
    NAMED(fputc_read), NAMED(fputc_string), NAMED(fgetc_string), NAMED(fputs_text), NAMED(fputs_stream), NAMED(fread_zero), NAMED(fread_none), NAMED(fread_text),
    NAMED(fread_stream), NAMED(fread_free), NAMED(fread_huge), NAMED(fwrite_zero), NAMED(fwrite_none), NAMED(fwrite_text),
    NAMED(fwrite_stream), NAMED(fwrite_free), NAMED(fwrite_huge), NAMED(fseek_null), NAMED(fseek_origin), NAMED(fseek_minus),
    NAMED(fseek_free), NAMED(ftell_null), NAMED(ungetc_null), NAMED(ungetc_eof), NAMED(ungetc_both), NAMED(ungetc_write),
    NAMED(setvbuf_null), NAMED(setvbuf_mode), NAMED(setvbuf_zero), NAMED(setvbuf_one), NAMED(setvbuf_huge), NAMED(fileno_null),
    NAMED(setmode_fd), NAMED(setmode_closed), NAMED(setmode_mode), NAMED(setmode_zero), NAMED(read_fd), NAMED(read_closed),
    NAMED(read_text), NAMED(read_huge), NAMED(printf_null), NAMED(printf_n), NAMED(fprintf_stream), NAMED(fprintf_format),
    NAMED(fprintf_read), NAMED(sprintf_text), NAMED(sprintf_format), NAMED(sprintf_n), NAMED(vsprintf_text), NAMED(qsort_empty),
    NAMED(qsort_base), NAMED(qsort_width), NAMED(qsort_compare), NAMED(qsort_none), NAMED(getenv_null), NAMED(gmtime_null),
    NAMED(gmtime_low), NAMED(gmtime_edge), NAMED(localtime_null), NAMED(localtime_low), NAMED(signal_odd), NAMED(signal_segv),
    NAMED(signal_one), NAMED(raise_odd), NAMED(raise_one), NAMED(setlocale_low), NAMED(setlocale_high),
    NAMED(setmbcp_odd), NAMED(strtod_null), NAMED(atof_null), NAMED(beginthreadex_null), NAMED(onexit_null), NAMED(atexit_null),
    NAMED(mkdir_null), NAMED(mkdir_empty), NAMED(remove_null), NAMED(remove_empty), NAMED(remove_missing), NAMED(free_null),
    NAMED(realloc_null), NAMED(malloc_huge), NAMED(calloc_huge), NAMED(calloc_most), NAMED(realloc_huge), NAMED(strerror_low),
    NAMED(strerror_high),
    NAMED(mode_0), NAMED(mode_1), NAMED(mode_2), NAMED(mode_3), NAMED(mode_4), NAMED(mode_5), NAMED(mode_6), NAMED(mode_7),
    NAMED(mode_8), NAMED(mode_9), NAMED(mode_10), NAMED(mode_11), NAMED(mode_12), NAMED(mode_13), NAMED(mode_14), NAMED(mode_15),
    NAMED(mode_16), NAMED(mode_17), NAMED(mode_18), NAMED(mode_19), NAMED(mode_21), NAMED(mode_23), NAMED(mode_24),
    NAMED(mode_25), NAMED(mode_26), NAMED(mode_27), NAMED(mode_28), NAMED(mode_29), NAMED(mode_30),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtbad: start\r\n");
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put("crtbad: end\r\n");
    ExitProcess(42);
}
