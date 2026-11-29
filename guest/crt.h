/* msvcrt.dll の関数 (cdecl) の宣言。sake では sake の msvcrt.dll (guest/crt/msvcrt.c)、Windows 実機
 * では OS の msvcrt.dll を呼ぶ。 */
#ifndef SAKE_GUEST_CRT_H
#define SAKE_GUEST_CRT_H

typedef unsigned int size_t;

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
IMPORT void qsort(void *base, size_t count, size_t width, int(__cdecl *compare)(const void *, const void *));

/* 起動と終わり。 */
IMPORT extern char *_acmdln;
IMPORT extern char **__initenv;
IMPORT extern char **_environ;
IMPORT extern int __argc;
IMPORT extern char **__argv;
IMPORT extern int _fmode;
IMPORT extern int _commode;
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
IMPORT void exit(int code);
IMPORT void _exit(int code);
IMPORT void _cexit(void);
IMPORT char *getenv(const char *name);

#endif
