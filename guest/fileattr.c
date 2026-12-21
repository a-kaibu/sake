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
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);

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
    SetLastError(MARK);
    done = GetDiskFreeSpaceA(root, &sectors, &bytes, &free_clusters, &clusters);
    answer(label, (DWORD)done);
    if (done) {
        put(label);
        put_value(".free_within_total", free_clusters <= clusters);
        put_value(" sector_power_of_two", bytes != 0 && (bytes & (bytes - 1)) == 0);
        put_value(" cluster_power_of_two", sectors != 0 && (sectors & (sectors - 1)) == 0);
        put("\r\n");
    }
    SetLastError(MARK);
    done = GetDiskFreeSpaceExA(root, &available, &total, &free);
    put(label);
    put(".ex");
    answer("", (DWORD)done);
    if (done) {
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fileattr: start\r\n");
    compares();
    local_times();
    free_spaces();
    attribute_changes();
    DeleteFileA("a.tmp");
    DeleteFileA("b.tmp");
    DeleteFileA("c.tmp");
    RemoveDirectoryA("d.dir");
    ExitProcess(42);
}
