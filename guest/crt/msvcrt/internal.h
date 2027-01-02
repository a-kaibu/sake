/*
 * sake の msvcrt.dll の部品の間で共有する宣言。部品 (guest/crt/msvcrt/ の .c) は guest/crt/msvcrt.c が
 * 一つの翻訳単位にまとめる。
 */
#ifndef SAKE_CRT_INTERNAL_H
#define SAKE_CRT_INTERNAL_H

#include "../../win.h"

/* msvcrt の time_t: 32 ビット版は 32 ビット、x64 版は 64 ビット (x64 の struct _finddata64i32_t・_stat64i32 と同じ)。 */
#ifdef _WIN64
typedef long long stamp;
/* 表せる時刻の最後 (3000 年 12 月 31 日 23 時 59 分 59 秒) とその年。 */
#define TIME_MAX 32535215999LL
#define LAST_YEAR 3000
#else
typedef long stamp;
/* 表せる時刻の最後 (2038 年 1 月 19 日 3 時 14 分 7 秒)。file_seconds は年の途中で終わる 2038 年を含めない。 */
#define TIME_MAX 0x7FFFFFFFL
#define LAST_YEAR 2037
#endif

typedef __SIZE_TYPE__ size_t;
typedef unsigned short WCHAR;
typedef unsigned long long u64;
/* 番地の幅の符号つきの整数 (ハンドルを番号として返す関数の戻り値)。 */
typedef __INTPTR_TYPE__ intptr_t;

/* 大きさの上限と、「限らない」・「入るだけ」(_TRUNCATE) を表す大きさ。 */
#define INT_MAX 0x7FFFFFFFu
#define UNLIMITED ((size_t)-1)
/* 終わりの 0 まで写す (入りきらなければ誤り)。 */
#define WHOLE ((size_t)-2)

typedef struct {
    LPVOID debug_info;
    long lock_count;
    long recursion_count;
    HANDLE owning_thread;
    HANDLE lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *section);
IMPORT void *WINAPI EncodePointer(void *pointer);
IMPORT WCHAR *WINAPI GetCommandLineW(void);
IMPORT WCHAR *WINAPI GetEnvironmentStringsW(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsW(WCHAR *block);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR *name, DWORD size);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

/* 確保 (heap.c)。 */
extern CRITICAL_SECTION heap_lock;
void *allocate(size_t n);
void *malloc(size_t n);
void free(void *p);
void *realloc(void *p, size_t n);

/* メモリと文字列 (string.c)。 */
void *memcpy(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);
size_t strlen(const char *s);
int strncmp(const char *a, const char *b, size_t n);
size_t strnlen(const char *s, size_t most);
size_t wcsnlen(const WCHAR *s, size_t most);
char *strchr(const char *s, int c);
char *strrchr(const char *s, int c);
char *strncat(char *to, const char *from, size_t n);

/* 文字の種類 (ctype.c)。 */
int isspace(int c);
int iswspace(WCHAR unit);
int tolower(int c);
int toupper(int c);

/* 数 (number.c)。 */
unsigned int divide(u64 *value, unsigned int base);

/* sake だけが持つ関数: 扱わない使い方で実行を止める (crates/sake/src/win/crt.rs の CASES の組)。 */
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);

/* msvcrt の中の錠の番号 (lock.c)。 */
#define IOB_SCAN_LOCK 1
#define TMPNAM_LOCK 3
#define ENV_LOCK 7
#define EXIT_LOCK1 8
#define SETLOCALE_LOCK 12
#define MB_CP_LOCK 13
#define STREAM_LOCKS 16
#define TOTAL_LOCKS 36
void lock_number(int number);
void unlock_number(int number);

/* 合図の関数 (signal.c)。 */
typedef void(__cdecl *Handler)(int);

/* 構造化例外 (except.c)。 */
typedef struct ExceptionRecord {
    DWORD code;
    DWORD flags;
    struct ExceptionRecord *record;
    void *address;
    DWORD params;
    __UINTPTR_TYPE__ info[15];
} ExceptionRecord;
typedef struct {
    ExceptionRecord *record;
    void *context;
} ExceptionPointers;
#define EXCEPTION_UNWINDING 2u
#define EXCEPTION_EXIT_UNWIND 4u
#define EXCEPTION_UNWIND (EXCEPTION_UNWINDING | EXCEPTION_EXIT_UNWIND)
/* 登録のハンドラの答え (EXCEPTION_DISPOSITION)。 */
#define CONTINUE_EXECUTION 0
#define CONTINUE_SEARCH 1
/* 行き先の枠を巻き戻している印。 */
#define EXCEPTION_TARGET_UNWIND 0x20u
/* __except の式の答え (EXCEPTION_CONTINUE_SEARCH・EXCEPTION_CONTINUE_EXECUTION)。 */
#define CONTINUE_SEARCH_FILTER 0
#define CONTINUE_EXECUTION_FILTER (-1)
__attribute__((noreturn)) void abort(void);
void _amsg_exit(int number);

/* ThreadData の actions の番号。SIGILL の関数は、不正な命令と特権命令の例外で別々に置く。 */
#define ACTION_FPE 0
#define ACTION_ILL 1
#define ACTION_PRIVILEGED 2
#define ACTION_SEGV 3
#define ACTION_COUNT 4

/* tmpnam の名前 (`\s` とプロセスの番号と `.` と番号) と終わりの 0 が入る字の数。 */
#define TEMP_NAME_ROOM 16

/* スレッドごとのデータ (thread.c)。 */
typedef struct {
    int error;
    DWORD os_error;
    unsigned int seed;
    /* _beginthreadex で作ったスレッドの開始関数と引数。 */
    unsigned int(WINAPI *start)(void *);
    void *argument;
    /* _beginthread で作ったスレッドの開始関数と、_endthread が閉じるハンドル (ほかのスレッドでは NULL)。 */
    void (*plain_start)(void *);
    HANDLE handle;
    /* strerror と _wcserror が書く文の入れ物。どちらも初めて要るときに取る (msvcrt の _errmsg と _werrmsg)。 */
    char *message;
    WCHAR *wide_message;
    /* tmpnam(NULL) と _wtmpnam(NULL) が返す名前の入れ物。 */
    char temp_name[TEMP_NAME_ROOM];
    WCHAR temp_units[TEMP_NAME_ROOM];
    /* SIGFPE・SIGILL・SIGSEGV の関数。 */
    Handler actions[ACTION_COUNT];
    /* gmtime・localtime が書く struct tm (秒・分・時・日・月・年・曜日・年の中の日・夏時間の 9 欄)。 */
    int calendar[9];
    /* asctime・ctime が返す文 ("Wed Jan 02 02:03:55 1980\n" と終わりの 0) と、_wasctime・_wctime が返す広い字の形。 */
    char date_text[26];
    WCHAR date_units[26];
    /* strtok と wcstok の続きの位置。 */
    char *token;
    WCHAR *wide_token;
    unsigned char *mb_token;
    /* _ecvt と _fcvt の返す数字の列。 */
    char cvt[350];
    /* _XcptFilter が関数を呼ぶ間の EXCEPTION_POINTERS (無ければ NULL)。 */
    void *pointers;
    /* 動いている catch の本体 (内側から) と、`throw;` が投げ直す例外の記録 (cxx.c)。 */
    struct Catching *catching;
    ExceptionRecord *exception;
#ifdef _WIN64
    /* catch の本体を例外が抜けた枠と、その枠の状態 (cxx64.c)。 */
    struct Resumed *resumed;
#endif
} ThreadData;
ThreadData *thread_data(void);
/* clock が数え始める時刻を控える (DLL を読み込む時)。 */
void clock_start(void);
/* strerror と _wcserror の入れ物の字の数。 */
#define MESSAGE_ROOM 134
void set_errno(int value);
/* sake のロケールは "C" だけで、_create_locale は無いので、NULL でないロケールは作れない。`_l` の関数はそれを確かめる。 */
void c_locale_only(const char *function, const void *locale);
void refuse(int error);
void invalid_parameter(void);

/* errno の値 (msvcrt の errno.h)。 */
#define ENOENT 2
#define E2BIG 7
#define ENOEXEC 8
#define EBADF 9
#define ECHILD 10
#define EAGAIN 11
#define ENOMEM 12
#define EACCES 13
#define EEXIST 17
#define EXDEV 18
#define EINVAL 22
#define EMFILE 24
#define ENOSPC 28
#define EPIPE 32
#define EDOM 33
#define ERANGE 34
#define ENOTEMPTY 41
#define EILSEQ 42
#define STRUNCATE 80

/* ファイルの番号 (lowio.c)。開き方は msvcrt の fcntl.h の値。 */
#define O_RDONLY 0x0000
#define O_WRONLY 0x0001
#define O_RDWR 0x0002
#define O_APPEND 0x0008
#define O_RANDOM 0x0010
#define O_SEQUENTIAL 0x0020
#define O_TEMPORARY 0x0040
#define O_CREAT 0x0100
#define O_TRUNC 0x0200
#define O_EXCL 0x0400
#define O_SHORT_LIVED 0x1000
#define O_TEXT 0x4000
#define O_BINARY 0x8000
/* 番号の印 (msvcrt の _osfile)。 */
#define FOPEN 0x01
#define FEOFLAG 0x02
#define FCRLF 0x04
#define FPIPE 0x08
#define FAPPEND 0x20
#define FDEV 0x40
#define FTEXT 0x80
extern int _fmode;
extern int _commode;
void map_os_error(DWORD os);
int fd_valid(int fd);
int fd_is_text(int fd);
int fd_is_device(int fd);
int fd_flags(int fd);
long lseek_fd(int fd, long offset, int origin);
int read_fd(int fd, void *buffer, unsigned int count);
int write_fd(int fd, const void *buffer, unsigned int count);
#define OPEN_STD_SWAP (-2)
#define CLOSE_STD_SWAP (-2)
/* 開くファイルの名前。units があれば 16 ビットの文字の名前で、bytes は見ない。 */
typedef struct {
    const char *bytes;
    const WCHAR *units;
} FileName;

/* 開いている間に他の口へ許すことの指定 (_fsopen の shflag)。 */
#define SH_DENYRW 0x10
#define SH_DENYWR 0x20
#define SH_DENYRD 0x30
#define SH_DENYNO 0x40
#define SH_SECURE 0x80

int open_fd(FileName name, int flags, int sharing);
int close_fd(int fd);
int commit_fd(int fd);
int std_handle_changes(int fd);

/* 流れ (stream.c・stdio.c)。FILE の並びと印は msvcrt の stdio.h と同じ。 */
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
/* 流れの緩衝の大きさ (msvcrt の _INTERNAL_BUFSIZ と _SMALL_BUFSIZ)。 */
#define INTERNAL_BUFSIZ 4096
#define SMALL_BUFSIZ 512

int fill_units(FILE *stream, int width);
/* 流れが開いているか (stream.c)。 */
int in_use(const FILE *stream);
extern FILE _iob[];
int flush_units(int c, FILE *stream, int width);
#define EOF (-1)
#define WEOF ((WCHAR)0xFFFF)
int wctomb(char *to, WCHAR unit);
#define IOREAD 0x0001
#define IOWRT 0x0002
#define IONBF 0x0004
#define IOMYBUF 0x0008
#define IOEOF 0x0010
#define IOERR 0x0020
#define IOSTRG 0x0040
#define IORW 0x0080
#define IOYOURBUF 0x0100
#define IOSETVBUF 0x0400
#define IOFEOF 0x0800
#define IOFLRTN 0x1000
#define IOCTRLZ 0x2000
#define IOCOMMIT 0x4000
void flush_all(void);

#endif
