// ファイルの大きさの上限 (`RLIMIT_FSIZE`) の場面。process.c が取り込む。

static sword six(word number, word a, word b, word c, word d, word e, word f);

#ifndef __i386__
#ifdef __aarch64__
enum { CALL_TRUNCATE_PATH = 45 };
#elif defined(__x86_64__)
enum { CALL_TRUNCATE_PATH = 76 };
#endif
static sword put_at(sword fd, const void *from, word count, word at) { return call4(CALL_PWRITE, (word)fd, (word)from, count, at); }
static sword reserve(sword fd, word mode, word at, word count) { return call4(CALL_FALLOCATE, (word)fd, mode, at, count); }
#else
enum { CALL_TRUNCATE_PATH = 92 };
static sword put_at(sword fd, const void *from, word count, word at) { return call5(CALL_PWRITE, (word)fd, (word)from, count, at, 0); }
static sword reserve(sword fd, word mode, word at, word count) { return six(CALL_FALLOCATE, (word)fd, mode, at, 0, count, 0); }
#endif

enum { LIMIT_FILE = 1, SIGNAL_FILE_SIZE = 25 };

static sword new_file(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, 01102 | flags, 0600); }

// 上限は出力の先のファイルにもかかるので、子は出力をパイプへ書き、親が後で写す。
static sword limited_child(int *pipe_ends) {
    call3(CALL_PIPE, (word)pipe_ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_DUP3, (word)pipe_ends[1], 1, 0);
        call3(CALL_CLOSE, (word)pipe_ends[0], 0, 0);
        call3(CALL_CLOSE, (word)pipe_ends[1], 0, 0);
    }
    return child;
}

static void copy_output(const int *pipe_ends) {
    static char said[1024];
    sword got;
    call3(CALL_CLOSE, (word)pipe_ends[1], 0, 0);
    while ((got = call3(CALL_READ, (word)pipe_ends[0], (word)said, sizeof said)) > 0) put(said, (word)got);
    call3(CALL_CLOSE, (word)pipe_ends[0], 0, 0);
    reap(-1);
}

static void file_size_limit(void) {
    static char path[] = "sized-000000000", other[] = "other-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof path - 2; own; at--, own /= 10) path[at] = other[at] = (char)('0' + own % 10);
    static char bytes[300];
    static word ignored[5] = {1};
    static struct { const char *from; word count; } pieces[2] = {{bytes, 30}, {bytes, 30}};
    static int ends[2], output[2];

    sword source = new_file(other, 0);
    number("source", call3(CALL_WRITE, (word)source, (word)bytes, 200));
    struct wide_limit before = got_limit(LIMIT_FILE);
    number("unlimited", before.soft == ~0ULL);

    if (limited_child(output) == 0) {
        call4(CALL_SIGACTION, SIGNAL_FILE_SIZE, (word)ignored, 0, 8);
        number("set", set_limit(LIMIT_FILE, 100, before.hard));
        sword fd = new_file(path, 0);
        number("within", call3(CALL_WRITE, (word)fd, (word)bytes, 60));
        number("crossing", call3(CALL_WRITE, (word)fd, (word)bytes, 60));
        number("past", call3(CALL_WRITE, (word)fd, (word)bytes, 60));
        number("nothing", call3(CALL_WRITE, (word)fd, (word)bytes, 0));
        number("at crossing", put_at(fd, bytes, 20, 90));
        number("at limit", put_at(fd, bytes, 20, 100));
        number("overwrite", put_at(fd, bytes, 20, 0));
        number("grow", call3(CALL_FTRUNCATE, (word)fd, 101, 0));
        number("to limit", call3(CALL_FTRUNCATE, (word)fd, 100, 0));
        number("shrink", call3(CALL_FTRUNCATE, (word)fd, 40, 0));
        number("path grow", call3(CALL_TRUNCATE_PATH, (word)path, 101, 0));
        number("path within", call3(CALL_TRUNCATE_PATH, (word)path, 80, 0));
        number("reserve within", reserve(fd, 0, 50, 50));
        number("reserve past", reserve(fd, 0, 50, 51));
        number("reserve kept", reserve(fd, 1, 50, 51));
        call3(CALL_LSEEK, (word)fd, 70, 0);
        number("vectored", call3(CALL_WRITEV, (word)fd, (word)pieces, 2));
        number("vectored past", call3(CALL_WRITEV, (word)fd, (word)pieces, 2));
        number("size", call3(CALL_LSEEK, (word)fd, 0, 2));
        number("append", call3(CALL_WRITE, (word)new_file(path, 02000), (word)bytes, 0));
        sword copy = new_file(path, 0);
        call3(CALL_LSEEK, (word)source, 0, 0);
        number("send crossing", call4(CALL_SENDFILE, (word)copy, (word)source, 0, 200));
        number("send past", call4(CALL_SENDFILE, (word)copy, (word)source, 0, 200));
        call3(CALL_LSEEK, (word)source, 0, 2);
        number("send empty", call4(CALL_SENDFILE, (word)copy, (word)source, 0, 200));
        number("range empty", six(CALL_COPY_RANGE, (word)source, 0, (word)copy, 0, 200, 0));
        call3(CALL_FTRUNCATE, (word)copy, 0, 0);
        call3(CALL_LSEEK, (word)copy, 0, 0);
        call3(CALL_LSEEK, (word)source, 0, 0);
        number("range crossing", six(CALL_COPY_RANGE, (word)source, 0, (word)copy, 0, 200, 0));
        number("range past", six(CALL_COPY_RANGE, (word)source, 0, (word)copy, 0, 200, 0));
        number("pipe", call3(CALL_PIPE, (word)ends, 0, 0));
        number("pipe write", call3(CALL_WRITE, (word)ends[1], (word)bytes, 300));
        // 上限より大きいファイルも読めて、上限の中は書ける。
        number("lower", set_limit(LIMIT_FILE, 10, before.hard));
        number("big within", put_at(source, bytes, 20, 0));
        number("big past", put_at(source, bytes, 20, 150));
        number("big shrink", call3(CALL_FTRUNCATE, (word)source, 150, 0));
        number("big same", call3(CALL_FTRUNCATE, (word)source, 150, 0));
        number("big grow", call3(CALL_FTRUNCATE, (word)source, 151, 0));
        leave(0);
    }
    copy_output(output);
    if (limited_child(output) == 0) {
        set_limit(LIMIT_FILE, 100, before.hard);
        sword fd = new_file(path, 0);
        number("fitting", call3(CALL_WRITE, (word)fd, (word)bytes, 150));
        call3(CALL_WRITE, (word)fd, (word)bytes, 1);
        leave(0);
    }
    copy_output(output);
    if (limited_child(output) == 0) {
        set_limit(LIMIT_FILE, 100, before.hard);
        call3(CALL_FTRUNCATE, (word)new_file(path, 0), 101, 0);
        leave(0);
    }
    copy_output(output);
    if (limited_child(output) == 0) {
        sword fd = new_file(path, 0);
        call3(CALL_FTRUNCATE, (word)fd, 100, 0);
        call3(CALL_LSEEK, (word)fd, 100, 0);
        set_limit(LIMIT_FILE, 100, before.hard);
        six(CALL_COPY_RANGE, (word)new_file(other, 0), 0, (word)fd, 0, 200, 0);
        leave(0);
    }
    copy_output(output);
    call3(CALL_UNLINKAT, (word)-100, (word)path, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)other, 0);
}
