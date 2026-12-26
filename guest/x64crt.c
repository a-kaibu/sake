/*
 * x64 の msvcrt.dll (7z.exe が使う)。確保・文字列・書式つきの出力・並べ替え (アプリの比較の関数を呼び返す)・atexit と、
 * exit が書きかけの出力を流すことを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "win.h"

typedef __SIZE_TYPE__ size_t;
/* 浮動小数点数を使うオブジェクトが参照する印 (C のランタイムが置くもの)。 */
int _fltused = 0;

IMPORT int printf(const char *format, ...);
IMPORT int sprintf(char *text, const char *format, ...);
IMPORT int puts(const char *text);
IMPORT void *malloc(size_t size);
IMPORT void *realloc(void *block, size_t size);
IMPORT void free(void *block);
IMPORT size_t strlen(const char *text);
IMPORT int strcmp(const char *a, const char *b);
IMPORT char *strcpy(char *to, const char *from);
IMPORT void qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
IMPORT int atoi(const char *text);
IMPORT int atexit(void (*function)(void));
IMPORT void exit(int code);
IMPORT void *fopen(const char *name, const char *mode);
IMPORT size_t fwrite(const void *data, size_t size, size_t count, void *file);
IMPORT size_t fread(void *data, size_t size, size_t count, void *file);
IMPORT int fclose(void *file);
IMPORT int remove(const char *name);
IMPORT int _mkdir(const char *name);
IMPORT char *_fullpath(char *full, const char *name, size_t size);
IMPORT int _putenv(const char *entry);
IMPORT char *getenv(const char *name);

/* x64 の _stat が書く形 (_stat64i32)。 */
typedef struct {
    unsigned int dev;
    unsigned short ino, mode;
    short nlink, uid, gid;
    unsigned int rdev;
    int size;
    long long atime, mtime, ctime;
} Status;

IMPORT int _stat(const char *name, Status *status);
IMPORT long long time(long long *timer);
IMPORT int *gmtime(const long long *timer);

/* x64 の _findfirst が書く形 (_finddata64i32_t)。 */
typedef struct {
    unsigned int attributes;
    long long created, accessed, written;
    unsigned int size;
    char name[260];
} FindData;

IMPORT __INTPTR_TYPE__ _findfirst(const char *pattern, FindData *found);
IMPORT int _findnext(__INTPTR_TYPE__ search, FindData *found);
IMPORT int _findclose(__INTPTR_TYPE__ search);

/* フォルダーを作り、ファイルを書き、読み、並べて、消す。 */
static void files(void) {
    static char path[260];
    static FindData found;
    char data[8] = {0};
    void *file;
    __INTPTR_TYPE__ search;
    size_t length;
    static Status status;
    long long now = -1;
    printf("mkdir=%d\n", _mkdir("x64crtdir"));
    file = fopen("x64crtdir/a.txt", "wb");
    printf("write=%d\n", (int)fwrite("abcde", 1, 5, file));
    fclose(file);
    file = fopen("x64crtdir/a.txt", "rb");
    printf("read=%d", (int)fread(data, 1, 7, file));
    printf(" data=%s\n", data);
    fclose(file);
    search = _findfirst("x64crtdir/*.txt", &found);
    printf("found=%s size=%u next=%d\n", found.name, found.size, _findnext(search, &found));
    _findclose(search);
    length = strlen(_fullpath(path, "x64crtdir/a.txt", sizeof path));
    printf("full=%s\n", path + length - 15);
    printf("stat=%d", _stat("x64crtdir/a.txt", &status));
    printf(" size=%d mode=%x positive=%d\n", status.size, status.mode, status.mtime > 0);
    printf("time=%d", (int)(time(&now) == now));
    printf(" positive=%d\n", now > 0);
    now = 4102444800ll;
    printf("year=%d\n", gmtime(&now)[5] + 1900);
    printf("putenv=%d", _putenv("X64CRT=value"));
    printf(" getenv=%s\n", getenv("X64CRT"));
    printf("remove=%d\n", remove("x64crtdir/a.txt"));
}

static int compare(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}

static void last(void) {
    puts("atexit");
}

void entry(void) {
    static char text[64];
    int numbers[] = {5, 3, 9, 1, 7};
    char *block;
    int i;
    printf("x64crt: start %d\n", (int)sizeof(void *));
    block = (char *)malloc(16);
    strcpy(block, "abcdef");
    block = (char *)realloc(block, 4096);
    printf("block=%s length=%d aligned=%d\n", block, (int)strlen(block), (int)(((__UINTPTR_TYPE__)block & 15) == 0));
    free(block);
    printf("%d %u %x %c %s %05d %-4d| %.3f %lld %p\n", -5, 4000000000u, 255, 'A', "str", 42, 7, 3.14159, 1234567890123ll, (void *)0x1234);
    printf("sprintf=%d [%s]\n", sprintf(text, "%I64d/%zu", -9000000000ll, sizeof(long)), text);
    qsort(numbers, 5, sizeof(int), compare);
    for (i = 0; i < 5; i++) printf("%d ", numbers[i]);
    printf("\natoi=%d strcmp=%d\n", atoi("  -123x"), strcmp("a", "b"));
    files();
    atexit(last);
    printf("x64crt: end\n");
    exit(42);
    ExitProcess(43);
}
