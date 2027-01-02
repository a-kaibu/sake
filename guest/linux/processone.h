// 他の利用者の持つ番号 1 のプロセスの `/proc/1`。caught.c が threaddirs.h の後に取り込む。init の中身は機械ごとに違うので、
// 許されることと、どの機械でも同じ欄だけを書く。

static void owned_by(const char *title, const char *path) {
    static u32 room[64];
    // (最後のリンクはたどらない)
    sword answer = call5(CALL_STATX, (word)-100, (word)path, 0x100, 0x7FF, (word)room);
    if (answer < 0) {
        line(title, (word)answer);
        return;
    }
    line(title, room[5]);
    line("mode", room[7] & 0xFFFF);
}

static void opened(const char *path) {
    sword fd = call3(CALL_OPEN, (word)path, 0, 0);
    line(path, fd < 0 ? (word)fd : 0);
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void linked(const char *path) {
    static char target[64];
    sword got = call3(CALL_READ_LINK, (word)path, (word)target, sizeof target);
    line(path, got < 0 ? (word)got : 0);
}

static void process_one(void) {
    if (!readable()) return;
    listed_numbers("/proc", 1, 1);
    directory_links("links", "/proc/1");
    directory_links("thread links", "/proc/1/task/1");
    owned_by("owner", "/proc/1");
    owned_by("program", "/proc/1/exe");
    owned_by("environment", "/proc/1/environ");
    owned_by("maps", "/proc/1/maps");
    owned_by("descriptors", "/proc/1/fd");
    owned_by("spaces", "/proc/1/ns");
    linked("/proc/1/exe");
    linked("/proc/1/cwd");
    linked("/proc/1/root");
    linked("/proc/1/ns/pid");
    linked("/proc/1/ns/mnt");
    linked("/proc/1/task/1/exe");
    opened("/proc/1/exe");
    opened("/proc/1/cwd");
    opened("/proc/1/root/etc");
    opened("/proc/1/environ");
    opened("/proc/1/maps");
    opened("/proc/1/fd");
    opened("/proc/1/ns");
    opened("/proc/1/task/1/maps");
    line("stat", read_file("/proc/1/stat") > 0 && begins(seen_text, "1 ("));
    read_file("/proc/1/status");
    line("process", field_is("Tgid:\t", 1));
    line("thread", field_is("Pid:\t", 1));
    line("parent", field_is("PPid:\t", 0));
    line("user", field_is("Uid:\t0\t0\t0\t", 0));
    line("group", field_is("Gid:\t0\t0\t0\t", 0));
    line("name", read_file("/proc/1/comm") > 1);
    line("arguments", read_file("/proc/1/cmdline") > 0);
    written("rename", "/proc/1/comm", "other");
}
