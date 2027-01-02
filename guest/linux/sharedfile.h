// 書ける `MAP_SHARED` のファイルの場面。process.c が取り込む。

static sword six(word number, word a, word b, word c, word d, word e, word f);

#ifndef __i386__
#ifdef __aarch64__
enum { SECOND_PAGE = 4096, CALL_MAP_FILE = 222, CALL_UNMAP_FILE = 215, CALL_PROTECT_FILE = 226, CALL_SYNC_FILE = 227, CALL_REMAP_FILE = 216 };
#elif defined(__x86_64__)
enum { SECOND_PAGE = 4096, CALL_MAP_FILE = 9, CALL_UNMAP_FILE = 11, CALL_PROTECT_FILE = 10, CALL_SYNC_FILE = 26, CALL_REMAP_FILE = 25 };
#endif
static sword read_at(sword fd, void *to, word count, word at) { return call4(CALL_PREAD, (word)fd, (word)to, count, at); }
static sword write_at(sword fd, const void *from, word count, word at) { return call4(CALL_PWRITE, (word)fd, (word)from, count, at); }
#else
enum { SECOND_PAGE = 1, CALL_MAP_FILE = 192, CALL_UNMAP_FILE = 91, CALL_PROTECT_FILE = 125, CALL_SYNC_FILE = 144, CALL_REMAP_FILE = 163 };
static sword read_at(sword fd, void *to, word count, word at) { return call5(CALL_PREAD, (word)fd, (word)to, count, at, 0); }
static sword write_at(sword fd, const void *from, word count, word at) { return call5(CALL_PWRITE, (word)fd, (word)from, count, at, 0); }
#endif

static volatile char *mapped(sword fd, word len, word prot) { return (volatile char *)six(CALL_MAP_FILE, 0, len, prot, 1, (word)fd, 0); }

static void shown_in_file(const char *name, sword fd, word at) {
    static char got[8];
    sword count = read_at(fd, got, 1, at);
    number(name, count == 1 ? got[0] : -1 + count);
}

static sword size_of(sword fd) { return call3(CALL_LSEEK, (word)fd, 0, 2); }

// `at` に触れた子の終わり方を書く。
static void touched(const char *name, volatile char *at) {
    if (fork_process() == 0) {
        number(name, *at);
        leave(0);
    }
    reap(-1);
}

static void shared_files(void) {
    static char path[] = "/dev/shm/shared-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof path - 2; own; at--, own /= 10) path[at] = (char)('0' + own % 10);
    sword fd = call4(CALL_OPENAT, (word)-100, (word)path, 01102, 0600);
    call3(CALL_FTRUNCATE, (word)fd, 10000, 0);

    volatile char *first = mapped(fd, 16384, 3);
    number("mapped", (word)first < (word)-4096);
    number("zero", first[5000]);
    first[0] = 'a';
    shown_in_file("store", fd, 0);
    write_at(fd, "b", 1, 1);
    number("load", first[1]);
    volatile char *second = mapped(fd, 16384, 3);
    first[2] = 'c';
    number("twin", second[2]);
    second[3] = 'd';
    number("twin back", first[3]);
    if (fork_process() == 0) {
        number("child sees", first[0]);
        first[4] = 'e';
        second[8000] = 'f';
        leave(0);
    }
    reap(-1);
    number("parent sees", first[4]);
    shown_in_file("child store", fd, 8000);

    // 終わりより先の、最後のページの残り。
    first[10001] = 'g';
    number("tail", second[10001]);
    number("size", size_of(fd));
    number("sync", call3(CALL_SYNC_FILE, (word)first, 16384, 4));
    number("sync bad", call3(CALL_SYNC_FILE, (word)first + 1, 4096, 4));
    touched("beyond", first + 12288);
    call3(CALL_FTRUNCATE, (word)fd, 14000, 0);
    number("grown", first[12288]);
    first[13000] = 'h';
    shown_in_file("grown store", fd, 13000);
    call3(CALL_FTRUNCATE, (word)fd, 100, 0);
    touched("cut", first + 5000);
    call3(CALL_FTRUNCATE, (word)fd, 10000, 0);
    number("cut away", first[5000] + first[8000]);

    // 記述子を閉じ、名前を消しても、対応づけは残る。
    sword again = call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    volatile char *reading = mapped(again, 4096, 1);
    number("denied", (sword)mapped(again, 4096, 3));
    number("guarded", call3(CALL_PROTECT_FILE, (word)reading, 4096, 3));
    first[6] = 'i';
    number("reader sees", reading[6]);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    first[7] = 'j';
    shown_in_file("after close", again, 7);
    call3(CALL_UNLINKAT, (word)-100, (word)path, 0);
    first[9] = 'k';
    shown_in_file("after unlink", again, 9);
    number("unmap", call3(CALL_UNMAP_FILE, (word)first, 16384, 0));
    second[11] = 'l';
    call3(CALL_UNMAP_FILE, (word)second, 16384, 0);
    shown_in_file("after unmap", again, 11);

    // 読むだけで置いた所を、書けるようにする。
    sword other = call4(CALL_OPENAT, (word)-100, (word)path, 01102, 0600);
    write_at(other, "m", 1, 0);
    volatile char *raised = mapped(other, 4096, 1);
    number("raise", call3(CALL_PROTECT_FILE, (word)raised, 4096, 3));
    raised[0] = 'n';
    shown_in_file("raised store", other, 0);
    // 途中の位置から映す。ページをまたぐ書き込みと、写したプロセスの書き込みも映る。
    volatile char *later = (volatile char *)six(CALL_MAP_FILE, 0, 8192, 3, 1, (word)other, SECOND_PAGE);
    call3(CALL_FTRUNCATE, (word)other, 16000, 0);
    later[10] = 'o';
    shown_in_file("offset store", other, 4106);
    *(volatile unsigned *)(later + 4094) = 0x71717171;
    shown_in_file("across", other, 8193);
    write_at(other, "r", 1, 4100);
    number("offset load", later[4]);
    for (int turn = 0; turn < 3; turn++) {
        if (fork_process() == 0) {
            later[20 + turn] = (char)('s' + turn);
            leave(0);
        }
        reap(-1);
        number("again", later[20 + turn]);
        shown_in_file("again in file", other, 4116 + (word)turn);
    }
    call3(CALL_CLOSE, (word)other, 0, 0);
    call3(CALL_CLOSE, (word)again, 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)path, 0);
}
