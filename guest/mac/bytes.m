// 大文字小文字を除いた比べ方、`__toupper`、`__strncpy_chk`、`floor`・`trunc`。
typedef unsigned long word;
typedef struct { void *base; word length; } Vector;
extern int printf(const char *, ...);
extern void *memset(void *, int, word);
extern int strcasecmp(const char *, const char *);
extern int strncasecmp(const char *, const char *, word);
extern int __toupper(int);
extern char *__strncpy_chk(char *, const char *, word, word);
extern double floor(double);
extern double trunc(double);

static void strings(void) {
    printf("case %d %d %d\n", strcasecmp("Hello", "hELLO"), strcasecmp("a", "C"), strcasecmp("\xc0", "a"));
    printf("ncase %d %d %d\n", strncasecmp("abcX", "ABCy", 3), strncasecmp("abcX", "ABCy", 4), strncasecmp("a", "b", 0));
    printf("upper %d %d %d %d\n", __toupper('a'), __toupper('Z'), __toupper(-1), __toupper(0xe9));
    char to[8];
    memset(to, '#', 8);
    __strncpy_chk(to, "ab", 6, 8);
    printf("strncpy %d %d %d %d %d %d %d\n", to[0], to[1], to[2], to[3], to[4], to[5], to[6]);
    double inputs[] = {2.5, -2.5, -0.5, 0.5, -0.0, 1e300, 4503599627370495.5, -__builtin_inf(), __builtin_nan("")};
    for (int i = 0; i < 9; i++) {
        volatile double value = inputs[i];
        double low = floor(value), cut = trunc(value);
        word a, b;
        __builtin_memcpy(&a, &low, 8);
        __builtin_memcpy(&b, &cut, 8);
        printf("round %d %lx %lx\n", i, a, b);
    }
}

int main(void) {
    strings();
    return 0;
}
