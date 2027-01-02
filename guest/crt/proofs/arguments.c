/*
 * guest/crt/msvcrt/ の関数の、引数の誤りと失敗の証明 (CBMC。msvcrt.c と同じ動かし方)。流れ・番号・確保・時刻・合図・ロケール・スレッドの
 * 本体をそのまま取り込み、kernel32 の関数だけをここで置く。デバッガへの知らせは OutputDebugStringA の回数で数える。知らせる所と
 * 知らせない所の決まりは測ったもの (guest/crtbad.golden・crtnull.golden・crtopened.golden)。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"
#include "../msvcrt/lock.c"
#include "../msvcrt/heap.c"
#include "../msvcrt/string.c"
#include "../msvcrt/ctype.c"
#include "../msvcrt/thread.c"
#include "../msvcrt/number.c"
#include "../msvcrt/sort.c"
#include "../msvcrt/startup.c"
#include "../msvcrt/env.c"
#include "../msvcrt/lowio.c"
#include "../msvcrt/openmode.c"
#include "../msvcrt/buffer.c"
#include "../msvcrt/stream.c"
#include "../msvcrt/stdio.c"
#include "../msvcrt/float.c"
#include "../msvcrt/scan.c"
#include "../msvcrt/locale.c"
#include "../msvcrt/signal.c"
#include "../msvcrt/time.c"
#include "../msvcrt/clock.c"
#include "../msvcrt/kinds.c"
#include "../msvcrt/folder.c"

DWORD nondet_dword(void);
int nondet_int(void);
long nondet_long(void);
size_t nondet_size(void);

/* スレッドのデータと、最後のエラーと、知らせの数。 */
static ThreadData data;
static DWORD last_error;
static int told;

LPVOID WINAPI TlsGetValue(DWORD index) {
    (void)index;
    last_error = 0;
    return &data;
}

DWORD WINAPI GetLastError(void) {
    return last_error;
}

void WINAPI SetLastError(DWORD error) {
    last_error = error;
}

void WINAPI OutputDebugStringA(const char *text) {
    __CPROVER_assert(text[0] == 'I', "msvcrt の決まった文");
    told++;
}

/* 錠は、取った数だけ外す。引数の誤りは、どの錠も取らずに戻る。 */
static int held;
static int may_lock;

void WINAPI EnterCriticalSection(CRITICAL_SECTION *section) {
    (void)section;
    if (!may_lock) {
        __CPROVER_assert(0, "引数を見る前に錠を取らない");
        __CPROVER_assume(0);
    }
    held++;
}

void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section) {
    (void)section;
    held--;
}

/* 止める所には来ない。 */
void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    __CPROVER_assert(0, "扱う範囲では止めない");
}

/* 領域が取れない。 */
LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect) {
    (void)address;
    (void)size;
    (void)type;
    (void)protect;
    last_error = 8;
    return NULL;
}

/* ディレクトリとファイルの関数: 渡った名前を覚え、os のエラーで失敗する。 */
static const char *named;
static DWORD os;

BOOL WINAPI CreateDirectoryA(LPCSTR name, LPVOID security) {
    (void)security;
    named = name;
    last_error = os;
    return FALSE;
}

BOOL WINAPI DeleteFileA(LPCSTR name) {
    named = name;
    last_error = os;
    return FALSE;
}

/* 書き出しの確かめ。成り行きは flushes。 */
static int flushes;
static int flushed;

BOOL WINAPI FlushFileBuffers(HANDLE file) {
    (void)file;
    flushed++;
    last_error = os;
    return flushes;
}


/* wanted の前の errno を、使わない番号にする。 */
#define UNTOUCHED 99
#define ANSWERS_LOCKED(locks, wanted, number, times) \
    do { \
        may_lock = (locks); \
        told = 0; \
        held = 0; \
        data.error = UNTOUCHED; \
        __CPROVER_assert((wanted), "答え"); \
        __CPROVER_assert(data.error == (number), "errno"); \
        __CPROVER_assert(told == (times), "デバッガへの知らせ"); \
        __CPROVER_assert(held == 0, "錠を外して戻る"); \
    } while (0)
#define ANSWERS(wanted, number, times) ANSWERS_LOCKED(1, wanted, number, times)
/* 引数の誤り: 錠を取らずに、EINVAL にして一度知らせる。 */
#define REFUSED(wanted) ANSWERS_LOCKED(0, wanted, EINVAL, 1)
/* 何もせずに戻る。 */
#define PASSES(wanted) ANSWERS_LOCKED(0, wanted, UNTOUCHED, 0)

static char text[4];

/* 範囲: msvcrt の C (CBMC)。NULL の流れと列、任意の数・大きさ・基準・形の引数の誤り。32 ビットに収まらない積は、一つの大きさが 15 まで。 */
/* cbmc::proof unwind(5) */
void msvcrt_stream_refuses(void) {
    int number = nondet_int();
    size_t size = nondet_size();
    size_t num = nondet_size();
    char *place = nondet_int() ? text : NULL;
    FILE *given = nondet_int() ? &_iob[3] : NULL;
    REFUSED(fgetc(NULL) == EOF);
    REFUSED(fputc(number, NULL) == EOF);
    REFUSED(ungetc(number, NULL) == EOF);
    REFUSED(_fileno(NULL) == -1);
    REFUSED(ferror(NULL) == 0);
    REFUSED(fclose(NULL) == EOF);
    REFUSED(ftell(NULL) == -1);
    if (place == NULL || given == NULL) {
        REFUSED(fputs(place, given) == EOF);
    }
    if (number < 0 || (number > 0 && (place == NULL || given == NULL))) {
        REFUSED(fgets(place, number, given) == NULL);
    }
    if (given != NULL) {
        PASSES(fgets(place, 0, given) == NULL);
    }
    if (given == NULL || number < 0 || number > 2) {
        REFUSED(fseek(given, nondet_long(), number) == -1);
    }
    if (size == 0 || num == 0) {
        PASSES(fread(place, size, num, given) == 0);
        PASSES(fwrite(place, size, num, given) == 0);
    } else if (place == NULL || given == NULL || (size < 16 && (u64)size * num > 0xFFFFFFFFu)) {
        REFUSED(fread(place, size, num, given) == 0);
        REFUSED(fwrite(place, size, num, given) == 0);
    }
    if (given == NULL || (number != IONBF && (size < 2 || size > INT_MAX || (number != IOFBF && number != IOLBF)))) {
        REFUSED(setvbuf(given, place, number, size) == -1);
    }
}

/* 範囲: msvcrt の C (CBMC)。使っていない流れ、書けない流れ、読めない流れ、文字列の流れの、印と errno と知らせ。 */
/* cbmc::proof unwind(5) */
void msvcrt_stream_states(void) {
    FILE *given = &_iob[3];
    int other = nondet_int() & (IOEOF | IOERR);
    int number = nondet_int();
    /* 使っていない流れ。 */
    given->_flag = other;
    ANSWERS(fgetc(given) == EOF, UNTOUCHED, 0);
    ANSWERS(ungetc(number, given) == EOF, UNTOUCHED, 0);
    ANSWERS(fseek(given, nondet_long(), 0) == -1, EINVAL, 0);
    ANSWERS(fclose(given) == EOF, UNTOUCHED, 0);
    /* 書けない流れと、読めない流れと、文字列の流れ。 */
    given->_flag = other | (nondet_int() ? IOREAD : 0);
    given->_cnt = 0;
    ANSWERS(fputc(number, given) == EOF && (given->_flag & IOERR) != 0, EBADF, 0);
    given->_flag = other | IOWRT;
    given->_cnt = 0;
    ANSWERS(fgetc(given) == EOF && (given->_flag & IOERR) != 0, UNTOUCHED, 0);
    given->_flag = other | IOWRT | IOSTRG;
    given->_cnt = 0;
    ANSWERS(fputc(number, given) == EOF && (given->_flag & IOERR) != 0, ERANGE, 0);
}

/* 範囲: msvcrt の C (CBMC)。緩衝の無い流れの、書き出しの確かめ (FlushFileBuffers) の有無と成り行き、任意の OS のエラー。 */
/* cbmc::proof unwind(5) */
void msvcrt_flush_commits(void) {
    FILE *given = &_iob[3];
    int commits = nondet_int() ? IOCOMMIT : 0;
    int opened = nondet_int() != 0;
    given->_flag = IOWRT | commits;
    given->_file = 3;
    fds[3].flags = opened ? FOPEN : 0;
    flushes = nondet_int() != 0;
    os = nondet_dword();
    flushed = 0;
    if (commits == 0) {
        ANSWERS(fflush(given) == 0 && flushed == 0, UNTOUCHED, 0);
    } else if (!opened) {
        ANSWERS(fflush(given) == EOF && flushed == 0, EBADF, 1);
    } else if (flushes) {
        ANSWERS(fflush(given) == 0 && flushed == 1, UNTOUCHED, 0);
    } else {
        ANSWERS(fflush(given) == EOF && data.os_error == os, EBADF, 0);
    }
}

/* 範囲: msvcrt の C (CBMC)。領域を取れないときの任意の大きさ。calloc の積は、一つの大きさが 15 まで。 */
/* cbmc::proof unwind(5) */
void msvcrt_heap_refuses(void) {
    size_t count = nondet_size();
    size_t size = nondet_size();
    static struct {
        Block head;
        char body[8];
    } have = {{16, 1}, {0}};
    ANSWERS(malloc(size) == NULL, ENOMEM, 0);
    if (size < 16) {
        ANSWERS(calloc(count, size) == NULL, ENOMEM, (u64)count * size > LARGEST ? 1 : 0);
    }
    ANSWERS(realloc(NULL, size) == NULL, ENOMEM, 0);
    if (size > 8) {
        ANSWERS(realloc(have.body, size) == NULL && have.head.used == 1, ENOMEM, 0);
    } else if (size > 0) {
        ANSWERS(realloc(have.body, size) == have.body, UNTOUCHED, 0);
    }
}

/* 引数の誤りと一つ以下の要素では、比べる関数を呼ばない (呼ぶ道はここで終わり、並べ替えの中を探さない)。 */
static int compares(const void *a, const void *b) {
    (void)a;
    (void)b;
    __CPROVER_assert(0, "比べる物が無い");
    __CPROVER_assume(0);
    return 0;
}

static unsigned int WINAPI starts(void *argument) {
    (void)argument;
    return 0;
}

/* 範囲: msvcrt の C (CBMC)。NULL と範囲の外の番号・大きさの引数の誤り、gmtime の -43200 秒より前、localtime の負の時刻。 */
/* cbmc::proof unwind(5) */
void msvcrt_other_refuses(void) {
    int number = nondet_int();
    size_t count = nondet_size();
    size_t width = nondet_size();
    char *place = nondet_int() ? text : NULL;
    Compare compare = nondet_int() ? compares : NULL;
    char *end = text;
    long early = nondet_long();
    REFUSED(_beginthreadex(NULL, nondet_dword(), NULL, NULL, nondet_dword(), NULL) == (HANDLE)-1);
    REFUSED(_beginthread(NULL, nondet_dword(), NULL) == (HANDLE)-1);
    REFUSED(mktime(NULL) == -1);
    REFUSED(_msize(NULL) == (size_t)-1);
    REFUSED(_strlwr_s(NULL, 4) == EINVAL);
    REFUSED(_wcsupr_s(NULL, 4) == EINVAL);
    REFUSED(_strset_s(NULL, 4, 'a') == EINVAL);
    REFUSED(_strnset_s(NULL, 4, 'a', 1) == EINVAL);
    REFUSED(_lfind_s(text, text, NULL, 1, NULL, NULL) == NULL);
    REFUSED(_lsearch_s(NULL, text, NULL, 1, NULL, NULL) == NULL);
    REFUSED(_aligned_malloc(count, 3) == NULL);
    REFUSED(_lfind(text, text, NULL, 1, compares) == NULL);
    REFUSED(_lsearch(NULL, text, NULL, 1, compares) == NULL);
    REFUSED((qsort_s(NULL, 2, 1, NULL, NULL), 1));
    REFUSED(bsearch_s(text, text, 2, 0, NULL, NULL) == NULL);
    REFUSED(asctime(NULL) == NULL);
    REFUSED(ctime(NULL) == NULL);
    REFUSED(getenv(NULL) == NULL);
    REFUSED(_wgetenv(NULL) == NULL);
    REFUSED(_putenv(NULL) == -1);
    REFUSED(_wputenv(NULL) == -1);
    REFUSED(gmtime(NULL) == NULL);
    REFUSED(atof(NULL) == 0.0);
    REFUSED(strtod(NULL, nondet_int() ? &end : NULL) == 0.0);
    REFUSED(strtod(NULL, &end) == 0.0 && end == NULL);
    if (early < -43200L) {
        ANSWERS(gmtime(&early) == NULL, EINVAL, 0);
    }
    if (early < 0L) {
        ANSWERS(localtime(&early) == NULL, UNTOUCHED, 0);
    }
    if ((place == NULL && count != 0) || width == 0 || compare == NULL) {
        REFUSED(nothing_to_sort(place, count, width, compare != NULL) == 1);
    } else {
        PASSES(nothing_to_sort(place, count, width, compare != NULL) == (count < 2));
    }
    REFUSED((qsort(NULL, 2, 1, compares), 1));
    REFUSED((qsort(text, 2, 0, compares), 1));
    REFUSED((qsort(text, 2, 1, NULL), 1));
    PASSES((qsort(NULL, 0, 1, compares), 1));
    PASSES((qsort(text, 1, 1, compares), 1));
    if (number != 2 && number != 4 && number != 8 && number != 11 && number != 15 && number != 21 && number != 22) {
        /* raise は、関数を置く所の無い番号の全てを同じ所で断る。 */
        __CPROVER_assert(action_of(number) == NULL, "知らない合図には関数を置く所が無い");
    }
    REFUSED(raise(0) == -1);
    REFUSED(raise(1) == -1);
    REFUSED(raise(23) == -1);
    REFUSED(raise(-1) == -1);
    if (number < 0 || number > 5) {
        REFUSED(setlocale(number, nondet_int() ? "C" : NULL) == NULL);
    } else {
        ANSWERS(setlocale(number, nondet_int() ? "C" : NULL)[0] == 'C', UNTOUCHED, 0);
    }
}

/* 範囲: msvcrt の C (CBMC)。任意の番号と形と前の印 (開いている番号は一つまで)。 */
/* cbmc::proof unwind(5) */
void msvcrt_setmode_answers(void) {
    int fd = nondet_int();
    int mode = nondet_int();
    unsigned char was = (unsigned char)nondet_int();
    fds[3].flags = was;
    if (fd != 3 || (was & FOPEN) == 0) {
        ANSWERS(_setmode(fd, mode) == -1, EBADF, 1);
        __CPROVER_assert(fds[3].flags == was, "印は変わらない");
    } else if (mode != O_TEXT && mode != O_BINARY) {
        REFUSED(_setmode(fd, mode) == -1);
        __CPROVER_assert(fds[3].flags == was, "印は変わらない");
    } else {
        ANSWERS(_setmode(fd, mode) == ((was & FTEXT) != 0 ? O_TEXT : O_BINARY), UNTOUCHED, 0);
        __CPROVER_assert(fds[3].flags == (unsigned char)(mode == O_TEXT ? was | FTEXT : was & ~FTEXT), "形だけが変わる");
    }
}

/* 測った失敗のエラー (guest/crtbad.golden ほか) で失敗し、NULL は空の名前として渡る。 */
/* cbmc::proof unwind(48) */
void msvcrt_folder_fails(void) {
    char *place = nondet_int() ? text : NULL;
    static const struct {
        DWORD os;
        int error;
    } pairs[] = {{2, ENOENT}, {3, ENOENT}, {5, EACCES}, {183, EEXIST}};
    unsigned int at = nondet_dword();
    __CPROVER_assume(at < 4);
    os = pairs[at].os;
    ANSWERS(_mkdir(place) == -1, pairs[at].error, 0);
    __CPROVER_assert(place != NULL ? named == place : named[0] == 0, "NULL は空の名前");
    ANSWERS(remove(place) == -1, pairs[at].error, 0);
    __CPROVER_assert(place != NULL ? named == place : named[0] == 0, "NULL は空の名前");
    __CPROVER_assert(data.os_error == os, "OS のエラーを残す");
}

/* 範囲: msvcrt の C (CBMC)。任意の番号。_s は 4 までの大きさと、NULL と 0 の大きさ。 */
/* cbmc::proof unwind(135) */
void msvcrt_error_texts(void) {
    static char narrow[4];
    static WCHAR wide[4];
    static WCHAR room[MESSAGE_ROOM];
    int number = nondet_int();
    size_t size = nondet_size();
    const char *whole = number >= 0 && number <= 42 ? error_texts[number] : "Unknown error";
    size_t at = nondet_size();
    REFUSED(strerror_s(NULL, size, number) == EINVAL);
    REFUSED(strerror_s(narrow, 0, number) == EINVAL);
    REFUSED(_wcserror_s(NULL, size, number) == EINVAL);
    REFUSED(_wcserror_s(wide, 0, number) == EINVAL);
    __CPROVER_assume(size > 0 && size <= 4 && at < size);
    /* どの文も 3 字より長い。 */
    ANSWERS(strerror_s(narrow, size, number) == 0, UNTOUCHED, 0);
    __CPROVER_assert(narrow[at] == (at == size - 1 ? 0 : whole[at]), "入るだけの字と終わりの 0");
    ANSWERS(_wcserror_s(wide, size, number) == 0, UNTOUCHED, 0);
    __CPROVER_assert(wide[at] == (at == size - 1 ? 0 : (unsigned char)whole[at]), "入るだけの単位と終わりの 0");
    data.wide_message = NULL;
    ANSWERS(_wcserror(number) == NULL, ENOMEM, 0);
    data.wide_message = room;
    ANSWERS(_wcserror(number) == room && room[at] == (unsigned char)whole[at], UNTOUCHED, 0);
}
