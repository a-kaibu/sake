/*
 * ファイルの時刻の比べ方と地方時からの変換 (CompareFileTime・LocalFileTimeToFileTime)、ディスクの空き
 * (GetDiskFreeSpaceA・GetDiskFreeSpaceExA)、属性を変える関数 (SetFileAttributesA) の縦断シナリオ。
 *
 * 機械ごとに違う値 (時刻の値、地方時のずれ、ディスクの大きさ) は書かず、関係 (往復で戻るか、ずれと合うか、
 * 空きが全体を超えないか) と戻り値・最後のエラーだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 * 終わりに作ったものを消す。
 */
#include "out.h"

typedef struct {
    DWORD low;
    DWORD high;
} FILETIME;

IMPORT LONG WINAPI CompareFileTime(const FILETIME *a, const FILETIME *b);
IMPORT BOOL WINAPI LocalFileTimeToFileTime(const FILETIME *local, FILETIME *utc);
IMPORT BOOL WINAPI GetDiskFreeSpaceA(LPCSTR root, DWORD *sectors_per_cluster, DWORD *bytes_per_sector, DWORD *free_clusters, DWORD *clusters);
IMPORT BOOL WINAPI GetDiskFreeSpaceExA(LPCSTR root, unsigned long long *available, unsigned long long *total, unsigned long long *free);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail_if_exists);
IMPORT BOOL WINAPI MoveFileExA(LPCSTR from, LPCSTR to, DWORD flags);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    char name[260];
    char alternate[14];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FIND_DATA *data);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void compare(const char *label, DWORD a_high, DWORD a_low, DWORD b_high, DWORD b_low) {
    FILETIME a;
    FILETIME b;
    a.low = a_low;
    a.high = a_high;
    b.low = b_low;
    b.high = b_high;
    SetLastError(MARK);
    answer(label, (DWORD)CompareFileTime(&a, &b));
}

static void compares(void) {
    compare("compare.equal", 1, 2, 1, 2);
    compare("compare.low_less", 1, 2, 1, 3);
    compare("compare.low_greater", 1, 3, 1, 2);
    compare("compare.high_less", 1, 0xFFFFFFFFu, 2, 0);
    compare("compare.high_greater", 2, 0, 1, 0xFFFFFFFFu);
    compare("compare.top_bit", 0x80000000u, 0, 0, 0);
    compare("compare.low_top_bit", 0, 0x80000000u, 0, 1);
    compare("compare.zero", 0, 0, 0, 0);
    compare("compare.max", 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0);
}

static unsigned long long value_of(const FILETIME *time) {
    return ((unsigned long long)time->high << 32) | time->low;
}

/* 地方時 `local` を UTC にし、ずれ (GetTimeZoneInformation の bias と、使われていれば夏時間の bias) と合うか、
 * FileTimeToLocalFileTime で戻るかを書く。 */
static void local_time(const char *label, DWORD high, DWORD low) {
    FILETIME local;
    FILETIME utc;
    unsigned long long back = 0;
    unsigned long long expected;
    TIME_ZONE_INFORMATION zone;
    DWORD id;
    BOOL done;
    LONG bias;
    local.low = low;
    local.high = high;
    utc.low = 0xAAAAAAAAu;
    utc.high = 0xAAAAAAAAu;
    id = GetTimeZoneInformation(&zone);
    bias = zone.bias + (id == 2 ? zone.daylight_bias : id == 1 ? zone.standard_bias : 0);
    SetLastError(MARK);
    done = LocalFileTimeToFileTime(&local, &utc);
    answer(label, (DWORD)done);
    expected = value_of(&local) + (unsigned long long)(long long)bias * 600000000ull;
    put(label);
    put_value(".matches_bias", value_of(&utc) == expected);
    FileTimeToLocalFileTime((const unsigned long long *)&utc, &back);
    put_value(" round_trip", back == value_of(&local));
    put("\r\n");
}

static void local_times(void) {
    FILETIME same;
    same.low = 0x12345678u;
    same.high = 0x01D2A1B3u;
    local_time("local.fixed", 0x01D2A1B3u, 0x12345678u);
    local_time("local.zero_high", 0, 0x10000000u);
    local_time("local.large", 0x7FFFFFF0u, 0);
    SetLastError(MARK);
    answer("local.same_buffer", (DWORD)LocalFileTimeToFileTime(&same, &same));
}

static void free_space(const char *label, LPCSTR root) {
    DWORD sectors = 0xAAAAAAAAu;
    DWORD bytes = 0xAAAAAAAAu;
    DWORD free_clusters = 0xAAAAAAAAu;
    DWORD clusters = 0xAAAAAAAAu;
    unsigned long long available = 0xAAAAAAAAAAAAAAAAull;
    unsigned long long total = 0xAAAAAAAAAAAAAAAAull;
    unsigned long long free = 0xAAAAAAAAAAAAAAAAull;
    BOOL done;
    BOOL done_ex;
    DWORD err, err_ex, attempt;
    /* 二つの関数の値は同じ瞬間のものではない。書き出しも空きを変えうるので、
     * 一切書く前に測り、空きクラスタが前後で変わらない一組だけを比べる。 */
    for (attempt = 0; attempt < 8; attempt++) {
        DWORD after_sectors, after_bytes, after_free, after_total;
        SetLastError(MARK);
        done = GetDiskFreeSpaceA(root, &sectors, &bytes, &free_clusters, &clusters);
        err = GetLastError();
        SetLastError(MARK);
        done_ex = GetDiskFreeSpaceExA(root, &available, &total, &free);
        err_ex = GetLastError();
        if (!done || !done_ex) {
            break;
        }
        if (GetDiskFreeSpaceA(root, &after_sectors, &after_bytes, &after_free, &after_total) &&
            sectors == after_sectors && bytes == after_bytes && free_clusters == after_free && clusters == after_total) {
            break;
        }
    }
    if (attempt == 8) {
        put("disk: no stable sample\r\n");
        ExitProcess(1);
    }
    SetLastError(err);
    answer(label, (DWORD)done);
    if (done) {
        put(label);
        put_value(".free_within_total", free_clusters <= clusters);
        put_value(" sector_power_of_two", bytes != 0 && (bytes & (bytes - 1)) == 0);
        put_value(" cluster_power_of_two", sectors != 0 && (sectors & (sectors - 1)) == 0);
        put("\r\n");
    }
    put(label);
    put(".ex");
    SetLastError(err_ex);
    answer("", (DWORD)done_ex);
    if (done_ex) {
        put(label);
        put_value(".ex.available_within_free", available <= free);
        put_value(" free_within_total", free <= total);
        put_value(" total_matches_clusters", total == (unsigned long long)clusters * sectors * bytes);
        put_value(" free_matches_clusters", free == (unsigned long long)free_clusters * sectors * bytes);
        put("\r\n");
    }
}

static void free_spaces(void) {
    unsigned long long total = 0xAAAAAAAAAAAAAAAAull;
    DWORD sectors = 0xAAAAAAAAu;
    DWORD bytes = 0xAAAAAAAAu;
    DWORD free_clusters = 0xAAAAAAAAu;
    DWORD clusters = 0xAAAAAAAAu;
    free_space("disk.null", NULL);
    free_space("disk.root", "C:\\");
    free_space("disk.lower", "c:\\");
    free_space("disk.no_slash", "C:");
    free_space("disk.dot", ".");
    free_space("disk.subdir", "C:\\Windows\\");
    free_space("disk.missing_drive", "Q:\\");
    free_space("disk.missing_dir", "C:\\nothing-here-sake\\");
    SetLastError(MARK);
    answer("disk.ex_only_total", (DWORD)GetDiskFreeSpaceExA("C:\\", NULL, &total, NULL));
    SetLastError(MARK);
    answer("disk.ex_all_null", (DWORD)GetDiskFreeSpaceExA("C:\\", NULL, NULL, NULL));
    SetLastError(MARK);
    answer("disk.only_sectors", (DWORD)GetDiskFreeSpaceA("C:\\", &sectors, NULL, NULL, NULL));
    SetLastError(MARK);
    answer("disk.only_clusters", (DWORD)GetDiskFreeSpaceA("C:\\", NULL, &bytes, &free_clusters, &clusters));
}

static void make(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(file, "AB", 2, &done, NULL);
    CloseHandle(file);
}

static void attributes_of(const char *label, const char *name) {
    DWORD attributes;
    SetLastError(MARK);
    attributes = GetFileAttributesA(name);
    answer(label, attributes);
}

static void set(const char *label, const char *name, DWORD attributes) {
    SetLastError(MARK);
    answer(label, (DWORD)SetFileAttributesA(name, attributes));
    put("  ");
    attributes_of(label, name);
}

static void attribute_changes(void) {
    HANDLE file;
    make("a.tmp");
    attributes_of("attr.created", "a.tmp");
    set("attr.readonly", "a.tmp", 0x1u);
    SetLastError(MARK);
    file = CreateFileA("a.tmp", GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    answer("attr.readonly.open_write", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    SetLastError(MARK);
    file = CreateFileA("a.tmp", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    answer("attr.readonly.open_read", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    SetLastError(MARK);
    file = CreateFileA("a.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    answer("attr.readonly.create_always", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    SetLastError(MARK);
    answer("attr.readonly.delete", (DWORD)DeleteFileA("a.tmp"));
    SetLastError(MARK);
    answer("attr.readonly.copy", (DWORD)CopyFileA("a.tmp", "b.tmp", FALSE));
    attributes_of("attr.readonly.copy.to", "b.tmp");
    SetLastError(MARK);
    answer("attr.readonly.copy_onto", (DWORD)CopyFileA("a.tmp", "b.tmp", FALSE));
    SetLastError(MARK);
    answer("attr.readonly.move", (DWORD)MoveFileA("a.tmp", "c.tmp"));
    attributes_of("attr.readonly.move.to", "c.tmp");
    set("attr.normal", "c.tmp", 0x80u);
    set("attr.zero", "c.tmp", 0);
    set("attr.hidden_system", "c.tmp", 0x2u | 0x4u);
    set("attr.archive", "c.tmp", 0x20u);
    set("attr.temporary", "c.tmp", 0x100u);
    set("attr.normal_with_others", "c.tmp", 0x80u | 0x1u);
    set("attr.directory_bit", "c.tmp", 0x10u);
    set("attr.compressed_bit", "c.tmp", 0x800u);
    set("attr.not_indexed", "c.tmp", 0x2000u);
    set("attr.offline", "c.tmp", 0x1000u);
    set("attr.unknown_bit", "c.tmp", 0x80000000u);
    set("attr.missing", "nothing.tmp", 0x1u);
    set("attr.missing_dir", "nodir\\nothing.tmp", 0x1u);
    CreateDirectoryA("d.dir", NULL);
    set("attr.dir_readonly", "d.dir", 0x1u);
    set("attr.dir_normal", "d.dir", 0x80u);
    set("attr.dir_hidden", "d.dir", 0x2u);
    set("attr.dir_zero", "d.dir", 0);
    SetFileAttributesA("b.tmp", 0x80u);
    SetFileAttributesA("c.tmp", 0x80u);
}

/* 属性の一つの立つ所ずつを、ふつうに戻したファイルとディレクトリへ立てて、残る属性を書く。 */
static void each_bit(void) {
    DWORD bit;
    char label[32];
    make("e.tmp");
    CreateDirectoryA("e.dir", NULL);
    for (bit = 0; bit < 32; bit++) {
        DWORD file_done;
        DWORD dir_done;
        DWORD file_attributes;
        DWORD dir_attributes;
        DWORD file_error;
        DWORD dir_error;
        SetFileAttributesA("e.tmp", 0x80u);
        SetFileAttributesA("e.dir", 0x80u);
        SetLastError(MARK);
        file_done = (DWORD)SetFileAttributesA("e.tmp", 1u << bit);
        file_error = GetLastError();
        file_attributes = GetFileAttributesA("e.tmp");
        SetLastError(MARK);
        dir_done = (DWORD)SetFileAttributesA("e.dir", 1u << bit);
        dir_error = GetLastError();
        dir_attributes = GetFileAttributesA("e.dir");
        label[0] = 'b';
        label[1] = (char)('0' + bit / 10);
        label[2] = (char)('0' + bit % 10);
        label[3] = 0;
        put("bit.");
        put(label);
        put_value(" file", file_done);
        put_value(" error", file_error);
        put_value(" now", file_attributes);
        put_value(" dir", dir_done);
        put_value(" error", dir_error);
        put_value(" now", dir_attributes);
        put("\r\n");
    }
    SetFileAttributesA("e.tmp", 0x80u);
    SetFileAttributesA("e.dir", 0x80u);
    DeleteFileA("e.tmp");
    RemoveDirectoryA("e.dir");
}

/* CreateFileA で作るときの属性の引数が、作ったファイルに残るか。 */
static void created_with(const char *label, DWORD disposition, DWORD attributes) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileA("f.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, disposition, attributes, NULL);
    answer(label, file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    put("  ");
    attributes_of(label, "f.tmp");
}

static void creations(void) {
    static const DWORD values[] = {0x1u, 0x2u, 0x4u, 0x6u, 0x20u, 0x80u, 0x100u, 0x1000u, 0x2000u, 0x10u, 0x800u, 0x40u, 0};
    static const char *const names[] = {"create.readonly", "create.hidden", "create.system", "create.hidden_system",
        "create.archive", "create.normal", "create.temporary", "create.offline", "create.not_indexed", "create.directory_bit",
        "create.compressed_bit", "create.device_bit", "create.zero"};
    DWORD i;
    for (i = 0; i < sizeof(values) / sizeof(values[0]); i++) {
        created_with(names[i], CREATE_NEW, values[i]);
        SetFileAttributesA("f.tmp", 0x80u);
        DeleteFileA("f.tmp");
    }
    /* 隠しのファイルへ隠しを付けずに CREATE_ALWAYS、付けて CREATE_ALWAYS、OPEN_EXISTING の属性は変えない。 */
    created_with("over.hidden.first", CREATE_NEW, 0x2u);
    created_with("over.hidden.create_always_plain", 2u, 0x80u);
    created_with("over.hidden.create_always_hidden", 2u, 0x2u);
    created_with("over.hidden.create_always_hidden_readonly", 2u, 0x3u);
    SetFileAttributesA("f.tmp", 0x2u);
    created_with("over.hidden.truncate_plain", 5u, 0x80u);
    created_with("over.hidden.open_always_plain", 4u, 0x1u);
    created_with("over.hidden.open_existing_readonly", 3u, 0x1u);
    SetFileAttributesA("f.tmp", 0x4u);
    created_with("over.system.create_always_plain", 2u, 0x80u);
    created_with("over.system.create_always_system", 2u, 0x4u);
    SetFileAttributesA("f.tmp", 0x80u);
    created_with("over.normal.create_always_hidden", 2u, 0x2u);
    SetFileAttributesA("f.tmp", 0x1u);
    created_with("over.readonly.truncate", 5u, 0x80u);
    created_with("over.readonly.open_always_rw", 4u, 0x80u);
    SetFileAttributesA("f.tmp", 0x100u);
    created_with("over.temporary.create_always_plain", 2u, 0x80u);
    SetFileAttributesA("f.tmp", 0x80u);
    DeleteFileA("f.tmp");
}

/* 読み取り専用・隠しの先への写しと置き換え、開いたままのファイルの属性、読み取り専用のディレクトリ。 */
static void targets(void) {
    HANDLE file;
    DWORD done = 0;
    make("g.tmp");
    make("h.tmp");
    SetFileAttributesA("h.tmp", 0x1u);
    SetLastError(MARK);
    answer("target.replace_readonly", (DWORD)MoveFileExA("g.tmp", "h.tmp", 1u));
    attributes_of("target.replace_readonly.from", "g.tmp");
    attributes_of("target.replace_readonly.to", "h.tmp");
    SetFileAttributesA("h.tmp", 0x2u);
    SetLastError(MARK);
    answer("target.copy_onto_hidden", (DWORD)CopyFileA("g.tmp", "h.tmp", FALSE));
    attributes_of("target.copy_onto_hidden.to", "h.tmp");
    SetFileAttributesA("h.tmp", 0x4u);
    SetLastError(MARK);
    answer("target.copy_onto_system", (DWORD)CopyFileA("g.tmp", "h.tmp", FALSE));
    attributes_of("target.copy_onto_system.to", "h.tmp");
    SetFileAttributesA("h.tmp", 0x2u);
    SetLastError(MARK);
    answer("target.replace_hidden", (DWORD)MoveFileExA("g.tmp", "h.tmp", 1u));
    attributes_of("target.replace_hidden.from", "g.tmp");
    attributes_of("target.replace_hidden.to", "h.tmp");
    SetFileAttributesA("g.tmp", 0x80u);
    SetFileAttributesA("h.tmp", 0x80u);
    DeleteFileA("g.tmp");
    make("g.tmp");
    SetFileAttributesA("g.tmp", 0x2u | 0x100u);
    SetLastError(MARK);
    answer("target.copy_hidden_source", (DWORD)CopyFileA("g.tmp", "i.tmp", FALSE));
    attributes_of("target.copy_hidden_source.to", "i.tmp");
    SetLastError(MARK);
    answer("target.move_hidden_source", (DWORD)MoveFileA("g.tmp", "j.tmp"));
    attributes_of("target.move_hidden_source.to", "j.tmp");
    SetFileAttributesA("i.tmp", 0x80u);
    SetFileAttributesA("j.tmp", 0x80u);
    DeleteFileA("h.tmp");
    DeleteFileA("i.tmp");
    DeleteFileA("j.tmp");

    make("k.tmp");
    file = CreateFileA("k.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    set("open.exclusive.readonly", "k.tmp", 0x1u);
    SetLastError(MARK);
    answer("open.exclusive.write_after", (DWORD)WriteFile(file, "CD", 2, &done, NULL));
    CloseHandle(file);
    SetFileAttributesA("k.tmp", 0x80u);
    DeleteFileA("k.tmp");

    CreateDirectoryA("r.dir", NULL);
    SetFileAttributesA("r.dir", 0x1u);
    SetLastError(MARK);
    file = CreateFileA("r.dir\\in.tmp", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0x80u, NULL);
    answer("rodir.create_inside", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    SetLastError(MARK);
    answer("rodir.delete_inside", (DWORD)DeleteFileA("r.dir\\in.tmp"));
    SetLastError(MARK);
    answer("rodir.mkdir_inside", (DWORD)CreateDirectoryA("r.dir\\sub", NULL));
    RemoveDirectoryA("r.dir\\sub");
    SetLastError(MARK);
    answer("rodir.rename", (DWORD)MoveFileA("r.dir", "s.dir"));
    attributes_of("rodir.rename.to", "s.dir");
    SetLastError(MARK);
    answer("rodir.remove", (DWORD)RemoveDirectoryA("s.dir"));
    attributes_of("rodir.remove.after", "s.dir");
    SetFileAttributesA("s.dir", 0x80u);
    RemoveDirectoryA("s.dir");
    RemoveDirectoryA("r.dir");

    make("t.tmp");
    set("name.trailing_slash", "t.tmp\\", 0x1u);
    set("name.empty", "", 0x1u);
    set("name.dot_dir", ".\\t.tmp", 0x2u);
    SetFileAttributesA("t.tmp", 0x80u);
    DeleteFileA("t.tmp");
}

/* ディスクの空きを問う名前の形。 */
static void more_disks(void) {
    make("u.tmp");
    CreateDirectoryA("v.dir", NULL);
    free_space("disk.file", "u.tmp");
    free_space("disk.rel_dir_no_slash", "v.dir");
    free_space("disk.rel_dir_slash", "v.dir\\");
    free_space("disk.windows_no_slash", "C:\\Windows");
    free_space("disk.empty", "");
    free_space("disk.forward_slash", "C:/");
    free_space("disk.backslash_only", "\\");
    free_space("disk.long_prefix", "\\\\?\\C:\\");
    DeleteFileA("u.tmp");
    RemoveDirectoryA("v.dir");
}

/* 第三回: 組み合わせた属性、深い所の無いディレクトリの空き、隠しを消す・置き換える・写す先の残る属性。 */
static void third(void) {
    make("w.tmp");
    CreateDirectoryA("w.dir", NULL);
    set("combo.dir_temporary_readonly", "w.dir", 0x101u);
    set("combo.dir_temporary_normal", "w.dir", 0x180u);
    set("combo.file_normal_hidden", "w.tmp", 0x82u);
    SetFileAttributesA("w.tmp", 0x6u);
    created_with("combo.over_hidden_system.hidden_only", 2u, 0x2u);
    created_with("combo.over_hidden_system.both", 2u, 0x6u);
    SetFileAttributesA("f.tmp", 0x2000u);
    created_with("combo.over_not_indexed.plain", 2u, 0x80u);
    SetFileAttributesA("f.tmp", 0x80u);
    DeleteFileA("f.tmp");
    SetFileAttributesA("w.tmp", 0x2u);
    SetLastError(MARK);
    answer("combo.delete_hidden", (DWORD)DeleteFileA("w.tmp"));
    make("x.tmp");
    make("y.tmp");
    SetFileAttributesA("x.tmp", 0x2u | 0x2000u);
    SetFileAttributesA("y.tmp", 0x2000u | 0x1000u);
    SetLastError(MARK);
    answer("combo.copy_hidden_onto_marked", (DWORD)CopyFileA("x.tmp", "y.tmp", FALSE));
    attributes_of("combo.copy_hidden_onto_marked.to", "y.tmp");
    SetFileAttributesA("x.tmp", 0x1u);
    SetFileAttributesA("y.tmp", 0x80u);
    SetLastError(MARK);
    answer("combo.replace_with_readonly_source", (DWORD)MoveFileExA("x.tmp", "y.tmp", 1u));
    attributes_of("combo.replace_with_readonly_source.to", "y.tmp");
    SetFileAttributesA("y.tmp", 0x80u);
    DeleteFileA("x.tmp");
    DeleteFileA("y.tmp");
    RemoveDirectoryA("w.dir");
    free_space("disk.missing_deeper", "C:\\nothing-here-sake\\deeper\\");
    free_space("disk.missing_relative", "nothing-here-sake");
}

/* 第四回: 書く・切り詰める・開くだけで ARCHIVE が付くか、印のあるディレクトリの検索、FALSE でない写しと移しの隠しの先。 */
static void opened_attributes(const char *label, int write, int truncate) {
    HANDLE file;
    DWORD done = 0;
    SetFileAttributesA("m.tmp", 0x2u);
    file = CreateFileA("m.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    if (write) WriteFile(file, "EF", 2, &done, NULL);
    if (truncate) SetEndOfFile(file);
    put("  ");
    attributes_of(label, "m.tmp");
    CloseHandle(file);
    put("  ");
    attributes_of(label, "m.tmp");
}

static int same_name(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void found(const char *wanted) {
    FIND_DATA data;
    HANDLE find = FindFirstFileA("n.dir\\*", &data);
    DWORD attributes = 0xFFFFFFFFu;
    if (find != INVALID_HANDLE_VALUE) {
        do {
            if (same_name(data.name, wanted)) attributes = data.attributes;
        } while (FindNextFileA(find, &data));
        FindClose(find);
    }
    put("find.");
    put(wanted);
    put_value(" attributes", attributes);
    put("\r\n");
}

static void fourth(void) {
    HANDLE file;
    make("m.tmp");
    opened_attributes("open.no_write", 0, 0);
    opened_attributes("open.write", 1, 0);
    opened_attributes("open.set_end", 0, 1);
    SetFileAttributesA("m.tmp", 0x80u);
    DeleteFileA("m.tmp");

    CreateDirectoryA("n.dir", NULL);
    file = CreateFileA("n.dir\\i.tmp", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0x80u, NULL);
    CloseHandle(file);
    SetFileAttributesA("n.dir\\i.tmp", 0x4u);
    CreateDirectoryA("n.dir\\s.dir", NULL);
    SetFileAttributesA("n.dir\\s.dir", 0x2u);
    SetFileAttributesA("n.dir", 0x3u);
    found(".");
    found("i.tmp");
    found("s.dir");
    SetFileAttributesA("n.dir", 0x80u);
    SetFileAttributesA("n.dir\\i.tmp", 0x80u);
    DeleteFileA("n.dir\\i.tmp");
    RemoveDirectoryA("n.dir\\s.dir");
    RemoveDirectoryA("n.dir");

    make("o.tmp");
    make("p.tmp");
    SetFileAttributesA("p.tmp", 0x2u);
    SetLastError(MARK);
    answer("hidden_target.copy_fail", (DWORD)CopyFileA("o.tmp", "p.tmp", TRUE));
    SetLastError(MARK);
    answer("hidden_target.move", (DWORD)MoveFileA("o.tmp", "p.tmp"));
    SetFileAttributesA("p.tmp", 0x1u);
    SetLastError(MARK);
    answer("readonly_target.copy_fail", (DWORD)CopyFileA("o.tmp", "p.tmp", TRUE));
    SetLastError(MARK);
    answer("readonly_target.move", (DWORD)MoveFileA("o.tmp", "p.tmp"));
    SetFileAttributesA("p.tmp", 0x80u);
    DeleteFileA("o.tmp");
    DeleteFileA("p.tmp");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fileattr: start\r\n");
    compares();
    local_times();
    free_spaces();
    attribute_changes();
    each_bit();
    creations();
    targets();
    more_disks();
    third();
    fourth();
    DeleteFileA("a.tmp");
    DeleteFileA("b.tmp");
    DeleteFileA("c.tmp");
    RemoveDirectoryA("d.dir");
    ExitProcess(42);
}
