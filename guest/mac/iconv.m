// `iconv_open`・`iconv`・`iconv_close` (libgit2 がファイル名の合成に使う組)。
typedef unsigned long word;
extern int printf(const char *, ...);
extern int *__error(void);
extern void *iconv_open(const char *, const char *);
extern word iconv(void *, char **, word *, char **, word *);
extern int iconv_close(void *);

#define ERR (*__error())

static void converted(void *handle, const char *text, word length, word room) {
    static char out[64];
    char *in = (char *)text, *to = out;
    word left = length, free = room;
    ERR = 0;
    word result = iconv(handle, &in, &left, &to, &free);
    printf("%ld %d %lu %lu %ld:", (long)result, ERR, left, free, (long)(in - text));
    for (char *at = out; at < to; at++) printf(" %02x", (unsigned char)*at);
    printf("\n");
}

int main(void) {
    void *handle = iconv_open("UTF-8", "UTF-8-MAC");
    printf("open %d\n", handle != (void *)-1);
    converted(handle, "abc", 3, 64);
    converted(handle, "abc", 3, 2);
    converted(handle, "abc", 3, 0);
    converted(handle, "a\0b", 3, 64);
    converted(handle, "", 0, 64);
    printf("reset %ld\n", (long)iconv(handle, 0, 0, 0, 0));
    printf("close %d\n", iconv_close(handle));
    ERR = 0;
    int none = iconv_close(0);
    printf("none %d %d\n", none, ERR);
    return 0;
}
