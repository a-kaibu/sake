// プロセスの組と `getrusage`。
typedef unsigned long word;
typedef struct { void *base; word length; } Vector;
extern int printf(const char *, ...);
extern int *__error(void);
extern void *memset(void *, int, word);
extern int getpid(void);
extern int getpgid(int);
extern int getsid(int);
extern int getrusage(int, void *);

#define ERR (*__error())

static void processes(void) {
    printf("pgid %d %d", getpgid(0) == getpgid(getpid()), getsid(0) == getsid(getpid()));
    ERR = 0;
    printf(" %d", getpgid(99999999));
    printf(" %d", ERR);
    printf(" %d", getsid(99999999));
    printf(" %d\n", ERR);
    static long usage[32];
    memset(usage, 0x55, sizeof usage);
    int result = getrusage(0, usage);
    printf("rusage %d %d %d %d", result, usage[0] >= 0, usage[4] > 0, usage[18] == 0x5555555555555555);
    printf(" %d", getrusage(-1, usage));
    ERR = 0;
    printf(" %d", getrusage(7, usage));
    printf(" %d\n", ERR);
}

int main(void) {
    processes();
    return 0;
}
