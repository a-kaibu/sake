// プロセスを作る: `posix_spawnp`・`fork`・`execvp`・`waitpid` と、記述子の引き継ぎと終わり方。
typedef int pid_t;

extern int printf(const char *, ...);
extern int fflush(void *);
extern long read(int, void *, unsigned long);
extern long write(int, const void *, unsigned long);
extern int pipe(int *);
extern int close(int);
extern int dup2(int, int);
extern int fcntl(int, int, ...);
extern pid_t getpid(void);
extern pid_t getppid(void);
extern void _exit(int);
extern void abort(void);
extern int _NSGetExecutablePath(char *, unsigned *);
extern int *__error(void);
extern pid_t fork(void);
extern int execvp(const char *, char *const *);
extern pid_t waitpid(pid_t, int *, int);
extern int posix_spawnp(pid_t *, const char *, const void *, const void *, char *const *, char *const *);
extern int posix_spawn_file_actions_init(void **);
extern int posix_spawn_file_actions_destroy(void **);
extern int posix_spawn_file_actions_adddup2(void **, int, int);
extern int posix_spawnattr_init(void **);
extern int posix_spawnattr_destroy(void **);
extern int posix_spawnattr_setflags(void **, short);
extern int posix_spawnattr_setpgroup(void **, pid_t);
extern int posix_spawnattr_setsigdefault(void **, const unsigned *);

static char self[1024];

static int same(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void said(const char *what, pid_t child) {
    int status = 0;
    pid_t reaped = waitpid(child, &status, 0);
    printf("%s reaped=%d status=%x\n", what, reaped == child, status);
    fflush(0);
}

static int child(int argc, char **argv, char **envp) {
    if (same(argv[1], "echo")) {
        char text[64];
        long got = read(0, text, sizeof text);
        write(1, text, got > 0 ? (unsigned long)got : 0);
        printf("child argc=%d arg=%s env=%s parented=%d\n", argc, argv[2], envp[0] ? envp[0] : "-", getppid() > 1);
        return 7;
    }
    if (same(argv[1], "abort")) abort();
    if (same(argv[1], "inherit")) {
        printf("child open5=%d open6=%d\n", fcntl(5, 1) >= 0, fcntl(6, 1) >= 0);
        return 0;
    }
    return 99;
}

int main(int argc, char **argv, char **envp) {
    if (argc > 1) return child(argc, argv, envp);
    unsigned size = sizeof self;
    _NSGetExecutablePath(self, &size);
    char *environment[] = {"SAKE=1", 0};

    // パイプで標準入出力を渡す posix_spawnp
    int in[2], out[2];
    pipe(in);
    pipe(out);
    void *actions = 0, *attributes = 0;
    printf("init %d %d\n", posix_spawn_file_actions_init(&actions), posix_spawnattr_init(&attributes));
    printf("add %d %d\n", posix_spawn_file_actions_adddup2(&actions, in[0], 0), posix_spawn_file_actions_adddup2(&actions, out[1], 1));
    unsigned defaults = 1u << 12;
    printf("set %d %d %d\n", posix_spawnattr_setflags(&attributes, 0x4 | 0x4000), posix_spawnattr_setpgroup(&attributes, 0), posix_spawnattr_setsigdefault(&attributes, &defaults));
    char *echo[] = {self, "echo", "one", 0};
    pid_t made = 0;
    write(in[1], "fed ", 4);
    int result = posix_spawnp(&made, self, &actions, &attributes, echo, environment);
    close(in[0]);
    close(in[1]);
    close(out[1]);
    printf("spawned %d %d\n", result, made > getpid());
    fflush(0);
    char text[256];
    long total = 0, got;
    while ((got = read(out[0], text + total, sizeof text - (unsigned long)total)) > 0) total += got;
    write(1, text, (unsigned long)total);
    said("echo", made);
    close(out[0]);
    printf("destroy %d %d\n", posix_spawn_file_actions_destroy(&actions), posix_spawnattr_destroy(&attributes));
    fflush(0);

    // 記述子の引き継ぎ (CLOEXEC は閉じる)
    dup2(1, 5);
    dup2(1, 6);
    fcntl(6, 2, 1);
    char *inherit[] = {self, "inherit", 0};
    result = posix_spawnp(&made, self, 0, 0, inherit, environment);
    said("inherit", made);

    // SIGABRT で終わる子
    char *aborting[] = {self, "abort", 0};
    posix_spawnp(&made, self, 0, 0, aborting, environment);
    said("abort", made);

    // 無い名前
    char *none[] = {"sake-no-such-command", 0};
    made = -5;
    printf("missing %d %d\n", posix_spawnp(&made, none[0], 0, 0, none, environment), made);
    fflush(0);

    // fork: 子の書いた値は親に見えない
    int value = 1;
    pid_t forked = fork();
    if (forked == 0) {
        value = 2;
        printf("forked child value=%d parented=%d\n", value, getppid() > 1);
        fflush(0);
        _exit(3);
    }
    said("fork", forked);
    printf("value=%d\n", value);
    fflush(0);

    // fork して execvp
    forked = fork();
    if (forked == 0) {
        char *again[] = {self, "inherit", 0};
        execvp(self, again);
        _exit(126);
    }
    said("exec", forked);
    forked = fork();
    if (forked == 0) {
        execvp(none[0], none);
        _exit(*__error());
    }
    said("noexec", forked);

    // 待つ子が無い
    int status = 0;
    pid_t reaped = waitpid(-1, &status, 0);
    printf("childless %d %d\n", reaped, *__error());
    return 0;
}
