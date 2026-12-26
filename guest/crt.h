/* msvcrt.dll の関数 (cdecl) の宣言。sake では sake の msvcrt.dll (guest/crt/msvcrt.c)、Windows 実機
 * では OS の msvcrt.dll を呼ぶ。 */
#ifndef SAKE_GUEST_CRT_H
#define SAKE_GUEST_CRT_H

typedef __SIZE_TYPE__ size_t;

IMPORT void *malloc(size_t n);
IMPORT void free(void *p);
IMPORT void *calloc(size_t count, size_t size);
IMPORT void *realloc(void *p, size_t n);
IMPORT void *memcpy(void *to, const void *from, size_t n);
IMPORT void *memmove(void *to, const void *from, size_t n);
IMPORT void *memset(void *to, int value, size_t n);
IMPORT int memcmp(const void *a, const void *b, size_t n);
IMPORT void *memchr(const void *p, int value, size_t n);
IMPORT size_t strlen(const char *s);
IMPORT int strcmp(const char *a, const char *b);
IMPORT int strncmp(const char *a, const char *b, size_t n);
IMPORT char *strcpy(char *to, const char *from);
IMPORT char *strncpy(char *to, const char *from, size_t n);
IMPORT char *strcat(char *to, const char *from);
IMPORT char *strchr(const char *s, int c);
IMPORT char *strrchr(const char *s, int c);
IMPORT char *strstr(const char *haystack, const char *needle);
IMPORT int _stricmp(const char *a, const char *b);
IMPORT char *_strdup(const char *s);
IMPORT int tolower(int c);
IMPORT int toupper(int c);
IMPORT int isspace(int c);
IMPORT int isxdigit(int c);
IMPORT int _setmbcp(int code_page);
IMPORT int _getmbcp(void);
IMPORT int _ismbblead(unsigned int c);
IMPORT int *_errno(void);
IMPORT int rand(void);
IMPORT void srand(unsigned int seed);
IMPORT long strtol(const char *text, char **end, int base);
IMPORT unsigned long strtoul(const char *text, char **end, int base);
IMPORT int atoi(const char *text);
IMPORT long atol(const char *text);
IMPORT long long _strtoi64(const char *text, char **end, int base);
IMPORT unsigned long long _strtoui64(const char *text, char **end, int base);
IMPORT long long _atoi64(const char *text);
IMPORT double atof(const char *text);
IMPORT double strtod(const char *text, char **end);
IMPORT int sscanf(const char *text, const char *format, ...);
IMPORT char *strtok(char *text, const char *delims);
IMPORT int sprintf(char *buffer, const char *format, ...);
IMPORT int vsprintf(char *buffer, const char *format, void *args);
IMPORT void qsort(void *base, size_t count, size_t width, int(__cdecl *compare)(const void *, const void *));

/* 起動と終わり。 */
IMPORT extern char *_acmdln;
IMPORT extern char **__initenv;
IMPORT extern char **_environ;
IMPORT extern int __argc;
IMPORT extern char **__argv;
IMPORT extern int _fmode;
IMPORT extern int _commode;
IMPORT extern int __mb_cur_max;
IMPORT char **__p__acmdln(void);
IMPORT int *__p__fmode(void);
IMPORT int *__p__commode(void);
IMPORT void __set_app_type(int type);
IMPORT void __setusermatherr(void *handler);
typedef struct {
    int new_mode;
} _startupinfo;
IMPORT int __getmainargs(int *argc, char ***argv, char ***env, int wildcard, _startupinfo *info);
typedef void(__cdecl *_PVFV)(void);
typedef int(__cdecl *_onexit_t)(void);
IMPORT void _initterm(_PVFV *begin, _PVFV *end);
IMPORT _onexit_t _onexit(_onexit_t function);
IMPORT int atexit(_PVFV function);
IMPORT __declspec(noreturn) void exit(int code);
IMPORT __declspec(noreturn) void _exit(int code);
IMPORT void _cexit(void);
IMPORT char *getenv(const char *name);
IMPORT int _putenv(const char *assignment);
IMPORT int system(const char *command);

/* 流れ (FILE の並びは msvcrt の stdio.h と同じ)。 */
typedef struct {
    char *_ptr;
    int _cnt;
    char *_base;
    int _flag;
    int _file;
    int _charbuf;
    int _bufsiz;
    char *_tmpfname;
} FILE;
IMPORT extern FILE _iob[];
#define stdin (&_iob[0])
#define stdout (&_iob[1])
#define stderr (&_iob[2])
#define EOF (-1)
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define _IOFBF 0x0000
#define _IOLBF 0x0040
#define _IONBF 0x0004
#define _O_TEXT 0x4000
#define _O_BINARY 0x8000
IMPORT FILE *_popen(const char *command, const char *mode);
IMPORT int _pclose(FILE *stream);
IMPORT FILE *fopen(const char *name, const char *mode);
IMPORT FILE *freopen(const char *name, const char *mode, FILE *stream);
IMPORT FILE *_fdopen(int fd, const char *mode);
IMPORT int fclose(FILE *stream);
IMPORT int ferror(FILE *stream);
IMPORT int fflush(FILE *stream);
IMPORT int fgetc(FILE *stream);
IMPORT int getchar(void);
IMPORT int getc(FILE *stream);
IMPORT char *fgets(char *text, int count, FILE *stream);
IMPORT int fputc(int c, FILE *stream);
IMPORT int fputs(const char *text, FILE *stream);
IMPORT int putc(int c, FILE *stream);
IMPORT int putchar(int c);
IMPORT int puts(const char *text);
IMPORT void rewind(FILE *stream);
IMPORT int feof(FILE *stream);
IMPORT size_t fread(void *buffer, size_t size, size_t count, FILE *stream);
IMPORT size_t fwrite(const void *buffer, size_t size, size_t count, FILE *stream);
IMPORT int fseek(FILE *stream, long offset, int origin);
IMPORT long ftell(FILE *stream);
IMPORT int ungetc(int c, FILE *stream);
IMPORT void setbuf(FILE *stream, char *buffer);
IMPORT int setvbuf(FILE *stream, char *buffer, int mode, size_t size);
IMPORT int _fileno(FILE *stream);
IMPORT int _setmode(int fd, int mode);
typedef __builtin_va_list va_list;
#define va_start(list, last) __builtin_va_start(list, last)
#define va_end(list) __builtin_va_end(list)
IMPORT int printf(const char *format, ...);
IMPORT int fprintf(FILE *stream, const char *format, ...);
IMPORT int vfprintf(FILE *stream, const char *format, va_list args);
IMPORT int vfwprintf(FILE *stream, const unsigned short *format, va_list args);
IMPORT int wprintf(const unsigned short *format, ...);
IMPORT int fwprintf(FILE *stream, const unsigned short *format, ...);


/* スレッド。 */
IMPORT HANDLE _beginthreadex(void *security, unsigned int stack, unsigned int(WINAPI *start)(void *), void *argument,
                             unsigned int flags, unsigned int *id);
IMPORT void _endthreadex(unsigned int code);


/* 非局所の飛び越し (jmp_buf は msvcrt の _JBLEN の 16 語)。 */
typedef int jmp_buf[16];
IMPORT int _setjmp3(jmp_buf buffer, int count, ...);
IMPORT __declspec(noreturn) void longjmp(jmp_buf buffer, int value);
#define setjmp(buffer) _setjmp3((buffer), 0)

/* "C" のロケール、エラーの文、広い文字の列。 */
#define LC_ALL 0
#define LC_COLLATE 1
#define LC_CTYPE 2
#define LC_MONETARY 3
#define LC_NUMERIC 4
#define LC_TIME 5
struct lconv {
    char *decimal_point;
    char *thousands_sep;
    char *grouping;
    char *int_curr_symbol;
    char *currency_symbol;
    char *mon_decimal_point;
    char *mon_thousands_sep;
    char *mon_grouping;
    char *positive_sign;
    char *negative_sign;
    char int_frac_digits;
    char frac_digits;
    char p_cs_precedes;
    char p_sep_by_space;
    char n_cs_precedes;
    char n_sep_by_space;
    char p_sign_posn;
    char n_sign_posn;
};
IMPORT char *setlocale(int category, const char *locale);
IMPORT struct lconv *localeconv(void);
IMPORT char *strerror(int number);
IMPORT size_t wcslen(const unsigned short *text);
IMPORT int __lconv_init(void);

/* W の起動の部品。 */
IMPORT extern unsigned short *_wcmdln;
IMPORT extern unsigned short **__winitenv;
IMPORT unsigned short **__p__wcmdln(void);
IMPORT unsigned short ***__p___winitenv(void);
IMPORT int __wgetmainargs(int *argc, unsigned short ***argv, unsigned short ***env, int wildcard, _startupinfo *info);
IMPORT int _getpid(void);

/* ファイルの属性・名前・一覧。 */
struct _finddata_t {
    unsigned int attrib;
    long time_create;
    long time_access;
    long time_write;
    unsigned long size;
    char name[260];
};
struct _stat {
    unsigned int st_dev;
    unsigned short st_ino;
    unsigned short st_mode;
    short st_nlink;
    short st_uid;
    short st_gid;
    unsigned int st_rdev;
    long st_size;
    long st_atime;
    long st_mtime;
    long st_ctime;
};
struct _stati64 {
    unsigned int st_dev;
    unsigned short st_ino;
    unsigned short st_mode;
    short st_nlink;
    short st_uid;
    short st_gid;
    unsigned int st_rdev;
    long long st_size;
    long st_atime;
    long st_mtime;
    long st_ctime;
};
IMPORT int _access(const char *name, int mode);
IMPORT int _chmod(const char *name, int mode);
IMPORT int _unlink(const char *name);
IMPORT int _wunlink(const unsigned short *name);
IMPORT char *_fullpath(char *out, const char *name, size_t room);
IMPORT long _findfirst(const char *pattern, struct _finddata_t *entry);
IMPORT int _findnext(long find, struct _finddata_t *entry);
IMPORT int _findclose(long find);
IMPORT int _stat(const char *name, struct _stat *status);
IMPORT int _stati64(const char *name, struct _stati64 *status);
IMPORT int _fstat(int fd, struct _stat *status);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT unsigned short *WINAPI GetCommandLineW(void);

/* 合図と異常な終わり。 */
typedef void(__cdecl *Handler)(int);
#define SIGINT 2
#define SIGILL 4
#define SIGFPE 8
#define SIGSEGV 11
#define SIGTERM 15
#define SIGBREAK 21
#define SIGABRT 22
#define SIG_DFL ((Handler)0)
#define SIG_IGN ((Handler)1)
#define SIG_ERR ((Handler)-1)
IMPORT Handler signal(int number, Handler action);
IMPORT int raise(int number);
IMPORT __declspec(noreturn) void abort(void);
IMPORT __declspec(noreturn) void _amsg_exit(int number);

/* 時刻。 */
IMPORT long time(long *timer);

/* msvcrt の中の錠。 */
IMPORT void _lock(int number);
IMPORT void _unlock(int number);

#endif
