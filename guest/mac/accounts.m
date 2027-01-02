// `faccessat`・`utimes` と利用者・グループの名前の引き当て (`staff` の所属は機械ごとの利用者なので、記録にだけ置く)。
typedef unsigned long word;
typedef struct { void *base; word length; } Vector;
extern int printf(const char *, ...);
extern int *__error(void);
extern int close(int);
extern int open(const char *, int, ...);
extern int unlink(const char *);
extern int faccessat(int, const char *, int, int);
extern int getpwnam_r(const char *, void *, char *, word, void **);
extern int getgrnam_r(const char *, void *, char *, word, void **);
extern int utimes(const char *, const long *);
extern int stat_inode64(const char *, void *) __asm("_stat$INODE64");

#define ERR (*__error())

static void names(void) {
    const char *path = "/private/tmp/sake-limits";
    unlink(path);
    close(open(path, 0x601, 0644));
    ERR = 0;
    printf("faccessat %d %d", faccessat(-2, path, 0, 0), faccessat(-2, path, 4, 0x10));
    printf(" %d", faccessat(-2, path, 1, 0));
    printf(" %d", ERR);
    printf(" %d", faccessat(-2, "/private/tmp/sake-none", 0, 0));
    printf(" %d\n", ERR);
    long times[4] = {1000, 5, 2000, 7};
    static long held[64];
    printf("utimes %d", utimes(path, times));
    stat_inode64(path, held);
    printf(" %ld %ld %ld %ld", held[4], held[5], held[6], held[7]);
    printf(" %d", utimes("/private/tmp/sake-none", times));
    printf(" %d\n", ERR);
    unlink(path);
    static word record[32];
    static char room[4096];
    void *found = 0;
    int result = getpwnam_r("root", record, room, sizeof room, &found);
    printf("pwnam %d %d %d\n", result, found != 0, found ? (int)((unsigned *)record)[4] : -1);
    result = getpwnam_r("sake-nobody-here", record, room, sizeof room, &found);
    printf("pwmissing %d %d\n", result, found != 0);
    result = getgrnam_r("wheel", record, room, sizeof room, &found);
    printf("grnam %d %d %d\n", result, found != 0, found ? (int)((unsigned *)record)[4] : -1);
    result = getgrnam_r("sake-nobody-here", record, room, sizeof room, &found);
    printf("grmissing %d %d\n", result, found != 0);
    result = getgrnam_r("wheel", record, room, 1, &found);
    printf("grsmall %d %d\n", result, found != 0);
}

typedef struct { char *name, *password; unsigned id; char **members; } Group;

static void group(const char *name) {
    Group record;
    static char room[4096];
    Group *found = 0;
    int result = getgrnam_r(name, &record, room, sizeof room, (void **)&found);
    printf("group %s %d %d", name, result, found == &record);
    if (found) {
        printf(" %s %s %u", record.name, record.password, record.id);
        printf(" %ld %ld %ld", record.name - room, record.password - room, (char *)record.members - room);
        for (char **member = record.members; *member; member++) printf(" %s@%ld", *member, *member - room);
    }
    printf("\n");
    for (long size = 1; size < 200; size++) {
        if (getgrnam_r(name, &record, room, size, (void **)&found) == 0) {
            printf("groupfits %s %ld\n", name, size);
            break;
        }
    }
}

int main(void) {
    names();
    group("wheel");
    group("daemon");
    return 0;
}
