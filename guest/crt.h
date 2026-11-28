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

#endif
