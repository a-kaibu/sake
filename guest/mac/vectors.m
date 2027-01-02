// `readv`・`writev`。
typedef unsigned long word;
typedef struct { void *base; word length; } Vector;
extern long write(int, const void *, word);
extern long read(int, void *, word);
extern int open(const char *, int, ...);
extern int unlink(const char *);
extern long lseek(int, long, int);
extern int printf(const char *, ...);
extern int *__error(void);
extern int pipe(int *);
extern int close(int);
extern long readv(int, const Vector *, int);
extern long writev(int, const Vector *, int);

#define ERR (*__error())

static void vectors(void) {
    int ends[2];
    pipe(ends);
    char a[] = "abc", b[] = "defgh";
    Vector out[3] = {{a, 3}, {0, 0}, {b, 5}};
    printf("writev %ld\n", writev(ends[1], out, 3));
    char x[2], y[10];
    Vector in[2] = {{x, 2}, {y, 10}};
    long got = readv(ends[0], in, 2);
    printf("readv %ld %.2s %.6s\n", got, x, y);
    ERR = 0;
    printf("writev0 %ld %d\n", writev(ends[1], out, 0), ERR);
    ERR = 0;
    printf("writevmany %ld %d\n", writev(ends[1], out, 1025), ERR);
    ERR = 0;
    printf("writevbad %ld %d\n", writev(99, out, 1), ERR);
    ERR = 0;
    printf("readv0 %ld %d\n", readv(ends[0], in, 0), ERR);
    ERR = 0;
    printf("writevorder %ld %d\n", writev(99, out, 0), ERR);
    ERR = 0;
    printf("writevreadend %ld %d\n", writev(ends[0], out, 1), ERR);
    ERR = 0;
    printf("readvwriteend %ld %d\n", readv(ends[1], in, 2), ERR);
    ERR = 0;
    printf("writevvector %ld %d\n", writev(ends[1], (const Vector *)1, 1), ERR);
    Vector wild[2] = {{a, 1}, {(void *)1, 3}};
    ERR = 0;
    printf("writevbase %ld %d\n", writev(ends[1], wild, 2), ERR);
    Vector huge[2] = {{a, 1}, {a, (word)-1}};
    ERR = 0;
    printf("writevhuge %ld %d\n", writev(ends[1], huge, 2), ERR);
    close(ends[1]);
    printf("drained %ld\n", readv(ends[0], in, 2));
    printf("readvend %ld\n", readv(ends[0], in, 2));
    close(ends[0]);
}

static void faults(void) {
    int ends[2];
    char a[] = "abcdef";
    pipe(ends);
    ERR = 0;
    printf("badboth %ld %d\n", writev(99, (const Vector *)1, 1), ERR);
    close(ends[0]);
    close(ends[1]);
    const char *path = "/private/tmp/sake-vectors";
    unlink(path);
    int fd = open(path, 0x602, 0644);
    Vector bad[2] = {{a, 3}, {(void *)1, 3}};
    ERR = 0;
    printf("filewritev %ld %d\n", writev(fd, bad, 2), ERR);
    printf("filesize %ld %ld\n", lseek(fd, 0, 1), lseek(fd, 0, 2));
    close(fd);
    unlink(path);
}

int main(void) {
    vectors();
    faults();
    return 0;
}
