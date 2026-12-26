/*
 * kernel32 の BeginUpdateResource・UpdateResource・EndUpdateResource (A・W 版) のゲスト。自分の実行ファイルの写しの
 * 資源を書き換えて、書き直されたファイルの見出し・節の表・資源の節のバイトを書く。失敗する呼び方は戻り値と最後の
 * エラーと、ファイルが変わったかを書く。
 */
#include "sehseen.h"

IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, DWORD *creation, DWORD *access, DWORD *write);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const DWORD *creation, const DWORD *access, const DWORD *write);
IMPORT BOOL WINAPI CreateHardLinkA(LPCSTR name, LPCSTR existing, void *security);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT HANDLE WINAPI BeginUpdateResourceA(LPCSTR name, BOOL delete_existing);
IMPORT HANDLE WINAPI BeginUpdateResourceW(const unsigned short *name, BOOL delete_existing);
IMPORT BOOL WINAPI UpdateResourceA(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size);
IMPORT BOOL WINAPI UpdateResourceW(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size);
IMPORT BOOL WINAPI EndUpdateResourceA(HANDLE update, BOOL discard);
IMPORT BOOL WINAPI EndUpdateResourceW(HANDLE update, BOOL discard);

#define MARK 1234u
#define ID(n) ((const void *)(DWORD)(n))
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))
#define ROOM 0x8000u

static unsigned char before[ROOM];
static unsigned char after[ROOM];
static unsigned char pattern[0x3001];
static DWORD before_size;
static DWORD after_size;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static DWORD read_all(const char *name, unsigned char *into) {
    HANDLE file = CreateFileA(name, 0x80000000u, 1, NULL, 3, 0x80u, NULL);
    DWORD size, got = 0, i;
    if (file == (HANDLE)(long)-1) {
        return 0;
    }
    size = GetFileSize(file, NULL);
    ReadFile(file, into, size < ROOM ? size : ROOM, &got, NULL);
    CloseHandle(file);
    for (i = got; i < got + 0x40u && i < ROOM; i++) {
        into[i] = 0;
    }
    return got;
}

static DWORD dword(const unsigned char *bytes, DWORD at) {
    return (DWORD)bytes[at] | (DWORD)bytes[at + 1] << 8 | (DWORD)bytes[at + 2] << 16 | (DWORD)bytes[at + 3] << 24;
}

static void put_byte(unsigned char value) {
    char text[3];
    text[0] = "0123456789abcdef"[value >> 4];
    text[1] = "0123456789abcdef"[value & 15];
    text[2] = 0;
    put(text);
}

/* 0 だけでない行を 16 バイトずつ書く。 */
static void put_bytes(const unsigned char *bytes, DWORD from, DWORD length) {
    DWORD at, i, sum = 0;
    for (at = 0x400; at < length; at++) {
        sum = sum * 31u + bytes[from + at];
    }
    if (length > 0x400) {
        put_value("  rest", sum);
        put("\r\n");
        length = 0x400;
    }
    for (at = 0; at < length; at += 16) {
        DWORD any = 0;
        for (i = 0; i < 16 && at + i < length; i++) {
            any |= bytes[from + at + i];
        }
        if (any == 0) {
            continue;
        }
        put_value("  +", at);
        put(" ");
        for (i = 0; i < 16 && at + i < length; i++) {
            put_byte(bytes[from + at + i]);
        }
        put("\r\n");
    }
}

/* 書き直されたファイル `after` を、元の `before` との違いと、資源の節のバイトで書く。 */
static void report(void) {
    DWORD nt, opt, count, table, rsrc, i, at;
    put_value(" size", after_size);
    put_value(" was", before_size);
    put("\r\n");
    if (after_size == 0 || after_size > ROOM) {
        return;
    }
    nt = dword(after, 0x3c);
    opt = nt + 24;
    count = dword(after, nt + 6) & 0xFFFFu;
    table = opt + (dword(after, nt + 20) & 0xFFFFu);
    put_value(" sections", count);
    put_value(" image", dword(after, opt + 56));
    put_value(" data", dword(after, opt + 8));
    put_value(" sum", dword(after, opt + 64));
    put("\r\n");
    for (at = 0; at < 0x400; at += 4) {
        if (dword(after, at) != dword(before, at)) {
            put_value(" header+", at);
            put_value(" now", dword(after, at));
            put_value(" was", dword(before, at));
            put("\r\n");
        }
    }
    rsrc = dword(after, opt + 96 + 16);
    put_value(" rsrc.va", rsrc);
    put_value(" rsrc.size", dword(after, opt + 96 + 20));
    put("\r\n");
    for (i = 0; i < count; i++) {
        DWORD entry = table + 40 * i;
        DWORD va = dword(after, entry + 12), vsize = dword(after, entry + 8);
        DWORD raw_size = dword(after, entry + 16), raw = dword(after, entry + 20);
        char name[9];
        DWORD k, same = 1;
        for (k = 0; k < 8; k++) {
            name[k] = (char)after[entry + k];
        }
        name[8] = 0;
        put(" section ");
        put(name);
        put_value(" va", va);
        put_value(" vsize", vsize);
        put_value(" raw", raw);
        put_value(" rawsize", raw_size);
        put_value(" flags", dword(after, entry + 36));
        if (rsrc >= va && rsrc < va + (vsize > raw_size ? vsize : raw_size)) {
            put("\r\n");
            put_bytes(after, raw, raw_size);
        } else {
            for (k = 0; k < raw_size && raw + k < ROOM; k++) {
                DWORD old = dword(before, table + 40 * i + 20) + k;
                if (old < ROOM && after[raw + k] != before[old]) {
                    same = 0;
                }
            }
            put_value(" same", same);
            put("\r\n");
        }
    }
    {
        DWORD last = table + 40 * (count - 1);
        DWORD end = dword(after, last + 20) + dword(after, last + 16);
        if (after_size > end) {
            put_value(" overlay", after_size - end);
            put("\r\n");
            put_bytes(after, end, after_size - end);
        }
    }
}

static void rewrite(const char *name, DWORD size) {
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80u, NULL);
    DWORD written = 0;
    WriteFile(file, before, size, &written, NULL);
    CloseHandle(file);
    before_size = read_all(name, before);
}

static void write16(DWORD at, DWORD value) {
    before[at] = (unsigned char)value;
    before[at + 1] = (unsigned char)(value >> 8);
}

static void write32(DWORD at, DWORD value) {
    write16(at, value & 0xFFFFu);
    write16(at + 2, value >> 16);
}

static void write_text(DWORD at, const char *text) {
    while (*text != 0) {
        before[at++] = (unsigned char)*text++;
    }
}

/* 節の表の `index` 番目の見出し。 */
static void section(DWORD index, const char *name, const DWORD *fields, DWORD characteristics) {
    DWORD at = 0x178 + 40 * index;
    write_text(at, name);
    write32(at + 8, fields[0]);
    write32(at + 12, fields[1]);
    write32(at + 16, fields[2]);
    write32(at + 20, fields[3]);
    write32(at + 36, characteristics);
}

/* 資源のディレクトリの頭。 */
static void directory(DWORD at, DWORD named, DWORD ids) {
    write16(at + 12, named);
    write16(at + 14, ids);
}

static void item(DWORD at, DWORD name, DWORD target) {
    write32(at, name);
    write32(at + 4, target);
}

static void leaf(DWORD at, DWORD address, DWORD size, DWORD codepage) {
    write32(at, address);
    write32(at + 4, size);
    write32(at + 8, codepage);
}

/* 書き換える小さな PE を `before` に作る。コンパイラの出す実行ファイルに依らないように、ここで組む。 */
static void make_image(void) {
    static const DWORD TEXT[] = {0x100, 0x1000, 0x200, 0x400};
    static const DWORD RDATA[] = {0x100, 0x2000, 0x200, 0x600};
    static const DWORD DATA[] = {0x1000, 0x3000, 0, 0};
    static const DWORD RSRC[] = {0x110, 0x4000, 0x200, 0x800};
    static const DWORD RELOC[] = {12, 0x5000, 0x200, 0xa00};
    DWORD i, r = 0x800;
    for (i = 0; i < 0xc00u; i++) {
        before[i] = 0;
    }
    write_text(0, "MZ");
    write32(0x3c, 0x80);
    write_text(0x80, "PE");
    write16(0x84, 0x14c);
    write16(0x86, 5);
    write16(0x94, 0xe0);
    write16(0x96, 0x102);
    write16(0x98, 0x10b);
    write32(0x9c, 0x200);
    write32(0xa0, 0x600);
    write32(0xa8, 0x1000);
    write32(0xac, 0x1000);
    write32(0xb0, 0x2000);
    write32(0xb4, 0x400000);
    write32(0xb8, 0x1000);
    write32(0xbc, 0x200);
    write16(0xc0, 4);
    write16(0xc8, 4);
    write32(0xd0, 0x6000);
    write32(0xd4, 0x400);
    write16(0xdc, 3);
    write32(0xe0, 0x100000);
    write32(0xe4, 0x1000);
    write32(0xe8, 0x100000);
    write32(0xec, 0x1000);
    write32(0xf4, 16);
    write32(0x98 + 96 + 16, 0x4000);
    write32(0x98 + 96 + 20, 0x110);
    write32(0x98 + 96 + 40, 0x5000);
    write32(0x98 + 96 + 44, 12);
    section(0, ".text", TEXT, 0x60000020u);
    section(1, ".rdata", RDATA, 0x40000040u);
    section(2, ".data", DATA, 0xC0000040u);
    section(3, ".rsrc", RSRC, 0x40000040u);
    section(4, ".reloc", RELOC, 0x42000040u);
    write32(0x400, 0x00c3c031u);
    write_text(0x600, "rdata");
    directory(r, 0, 2);
    item(r + 0x10, 1, 0x80000020u);
    item(r + 0x18, 10, 0x80000038u);
    directory(r + 0x20, 1, 0);
    item(r + 0x30, 0x800000e8u, 0x80000058u);
    directory(r + 0x38, 1, 1);
    item(r + 0x48, 0x800000f0u, 0x80000070u);
    item(r + 0x50, 10, 0x80000088u);
    directory(r + 0x58, 0, 1);
    item(r + 0x68, 0x409, 0xa8);
    directory(r + 0x70, 0, 1);
    item(r + 0x80, 0x409, 0xb8);
    directory(r + 0x88, 0, 2);
    item(r + 0x98, 0x409, 0xc8);
    item(r + 0xa0, 0x411, 0xd8);
    leaf(r + 0xa8, 0x40fc, 3, 0);
    leaf(r + 0xb8, 0x4100, 5, 0);
    leaf(r + 0xc8, 0x4108, 3, 1252);
    leaf(r + 0xd8, 0x410c, 2, 932);
    write16(r + 0xe8, 3);
    write16(r + 0xea, 'Z');
    write16(r + 0xec, 'E');
    write16(r + 0xee, 'D');
    write16(r + 0xf0, 5);
    write16(r + 0xf2, 'A');
    write16(r + 0xf4, 'L');
    write16(r + 0xf6, 'P');
    write16(r + 0xf8, 'H');
    write16(r + 0xfa, 'A');
    write_text(r + 0xfc, "zed");
    write_text(r + 0x100, "alpha");
    write_text(r + 0x108, "ten");
    write_text(r + 0x10c, "ja");
    write32(0xa00, 0x1000);
    write32(0xa04, 12);
}

static void fresh(const char *name) {
    make_image();
    rewrite(name, 0xc00);
}

static void shown(const char *title, BOOL result) {
    DWORD error = GetLastError();
    put(title);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
}

static void finish(const char *name, HANDLE update, BOOL discard) {
    SetLastError(MARK);
    shown("end", EndUpdateResourceA(update, discard));
    after_size = read_all(name, after);
    report();
}

static HANDLE begin(const char *name, BOOL delete_existing) {
    HANDLE update;
    SetLastError(MARK);
    update = BeginUpdateResourceA(name, delete_existing);
    shown("begin", update != NULL);
    return update;
}

static BOOL set(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size) {
    BOOL result;
    SetLastError(MARK);
    result = UpdateResourceA(update, type, name, language, data, size);
    shown(" update", result);
    return result;
}

static HANDLE held_update;
static const void *held_type;
static const void *held_name;
static const void *held_data;
static DWORD held_size;
static DWORD answered;

static void call_update(void) {
    answered = (DWORD)UpdateResourceA(held_update, held_type, held_name, 0x409, held_data, held_size);
}

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    (void)ctx;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* 読めない番地を渡す書き換え。 */
static void tried(const char *title, HANDLE update, const void *type, const void *name, const void *data, DWORD size) {
    Registration frame;
    DWORD error;
    held_update = update;
    held_type = type;
    held_name = name;
    held_data = data;
    held_size = size;
    put(title);
    SetLastError(MARK);
    if (attempt(&frame, on_fault, call_update) == 0) {
        error = GetLastError();
        put_value(" result", answered);
        put_value(" error", error);
    } else {
        put_value(" raised", seen.code);
        put_value(" at", seen.info[1]);
    }
    put("\r\n");
}

/* 読み込んだ `before` を直してから `name` に書き直す。 */

/* 見出しの中の、資源のディレクトリの位置を持つ節の見出し。 */
static DWORD section_of_resources(void) {
    DWORD nt = dword(before, 0x3c), opt = nt + 24, table = opt + (dword(before, nt + 20) & 0xFFFFu), i;
    DWORD rsrc = dword(before, opt + 96 + 16);
    for (i = 0; i < (dword(before, nt + 6) & 0xFFFFu); i++) {
        if (dword(before, table + 40 * i + 12) == rsrc) {
            return table + 40 * i;
        }
    }
    return 0;
}

static void poke(DWORD at, DWORD value) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        before[at + i] = (unsigned char)(value >> (8 * i));
    }
}

static void one_delete(const char *title, const void *type, const void *name, DWORD language) {
    HANDLE update;
    put(title);
    put("\r\n");
    fresh("i.exe");
    update = begin("i.exe", 0);
    set(update, type, name, language, NULL, 0);
    set(update, ID(10), "later", 0x409, "y", 1);
    SetLastError(MARK);
    shown("end", EndUpdateResourceA(update, 0));
}

static void ended(const char *title, HANDLE update, BOOL discard) {
    SetLastError(MARK);
    shown(title, EndUpdateResourceA(update, discard));
}

/* `before` の節の見出しのうち名前が `name` のもの。無ければ 0。 */
static DWORD section_named(const char *name) {
    DWORD nt = dword(before, 0x3c), table = nt + 24 + (dword(before, nt + 20) & 0xFFFFu), i, k;
    for (i = 0; i < (dword(before, nt + 6) & 0xFFFFu); i++) {
        for (k = 0; name[k] != 0 && before[table + 40 * i + k] == (unsigned char)name[k]; k++) {
        }
        if (name[k] == 0) {
            return table + 40 * i;
        }
    }
    return 0;
}

/* 資源のディレクトリを消し、資源の節の名前を .zzz にする。 */
static void drop_resources(void) {
    DWORD nt = dword(before, 0x3c), header = section_of_resources();
    poke(nt + 24 + 96 + 16, 0);
    poke(nt + 24 + 96 + 20, 0);
    poke(header, 0x7a7a7a2eu);
    poke(header + 4, 0);
}

/* `before` に読んだものと、元のファイルが同じ中身か。 */
static void fresh_compare(void) {
    DWORD i, same = 1, size = before_size;
    fresh("cmp.exe");
    if (size != before_size) {
        same = 0;
    } else {
        after_size = read_all("h2.exe", after);
        for (i = 0; i < size; i++) {
            same &= after[i] == before[i];
        }
    }
    put(" h2.unchanged=");
    put_hex(same);
    put("\r\n");
}

static DWORD debug_case;

/* 節の表の節 `name` の、欄 `field` の値。 */
static DWORD of_section(const char *name, DWORD field) {
    return dword(before, section_named(name) + field);
}

/* IMAGE_DEBUG_DIRECTORY を `at` (ファイルの位置) に書く。 */
static void debug_entry(DWORD at, DWORD address, DWORD pointer, DWORD size) {
    DWORD i;
    for (i = 0; i < 28; i += 4) {
        poke(at + i, 0);
    }
    poke(at + 12, 2);
    poke(at + 16, size);
    poke(at + 20, address);
    poke(at + 24, pointer);
}

/* 書き直した `after` の中の、番地 `address` の中身の位置。どの節にも無ければ 0。 */
static DWORD position(DWORD address) {
    DWORD nt = dword(after, 0x3c), table = nt + 24 + (dword(after, nt + 20) & 0xFFFFu), i;
    for (i = 0; i < (dword(after, nt + 6) & 0xFFFFu); i++) {
        DWORD header = table + 40 * i, start = dword(after, header + 12);
        if (address >= start && address - start < dword(after, header + 16)) {
            return dword(after, header + 20) + address - start;
        }
    }
    return 0;
}

static void debug_probe(DWORD which) {
    HANDLE update;
    DWORD nt, directory, at, size, count = which == 3 || which == 7 ? 2 : 1, overlay = 0, i, length;
    DWORD text_end, rdata_va, rdata_raw, reloc_va, reloc_raw;
    fresh("dbg.exe");
    nt = dword(before, 0x3c);
    text_end = of_section(".text", 16);
    rdata_va = of_section(".rdata", 12);
    rdata_raw = of_section(".rdata", 20);
    reloc_va = of_section(".reloc", 12);
    reloc_raw = of_section(".reloc", 20);
    poke(section_named(".text") + 8, text_end);
    at = of_section(".text", 20) + text_end - 0x80;
    directory = of_section(".text", 12) + text_end - 0x80;
    size = before_size;
    if (which == 6) {
        poke(section_named(".reloc") + 8, of_section(".reloc", 16));
        at = reloc_raw + of_section(".reloc", 16) - 0x40;
        directory = reloc_va + of_section(".reloc", 16) - 0x40;
    }
    if (which == 0) {
        debug_entry(at, 0, size + 0x40, 0x40);
        overlay = 0x100;
    } else if (which == 1) {
        debug_entry(at, rdata_va + 0x10, rdata_raw + 0x10, 0x20);
        overlay = 0x40;
    } else if (which == 2) {
        debug_entry(at, reloc_va + 0x10, reloc_raw + 0x10, 0x20);
    } else if (which == 3) {
        debug_entry(at, rdata_va + 0x10, rdata_raw + 0x10, 0x20);
        debug_entry(at + 28, 0, size, 0x40);
        overlay = 0x40;
    } else if (which == 4) {
        debug_entry(at, 0, rdata_raw + 0x10, 0x20);
        overlay = 0x40;
    } else if (which == 5) {
        count = 0;
        overlay = 0x40;
    } else if (which == 7) {
        debug_entry(at, 0, size + 0x60, 0x20);
        debug_entry(at + 28, 0, size + 0x20, 0x20);
        overlay = 0x80;
    } else if (which == 8) {
        debug_entry(at, 0, of_section(".rsrc", 20) + 0x10, 0x20);
        overlay = 0x40;
    } else {
        debug_entry(at, 0, size, 0x40);
        overlay = 0x40;
    }
    poke(nt + 24 + 96 + 6 * 8, directory);
    poke(nt + 24 + 96 + 6 * 8 + 4, 28 * count);
    for (i = 0; i < overlay; i++) {
        before[size + i] = (unsigned char)(i + 1);
    }
    rewrite("dbg.exe", size + overlay);
    put("== debug ");
    put_hex(which);
    put(" was=");
    put_hex(size);
    put("\r\n");
    update = begin("dbg.exe", 0);
    set(update, ID(10), "grow", 0x409, pattern, 0x1001);
    ended("end", update, 0);
    length = read_all("dbg.exe", after);
    put(" size=");
    put_hex(length);
    nt = dword(after, 0x3c);
    put(" reloc=");
    put_hex(dword(after, nt + 24 + 96 + 5 * 8));
    put(" debug=");
    put_hex(dword(after, nt + 24 + 96 + 6 * 8));
    put(",");
    put_hex(dword(after, nt + 24 + 96 + 6 * 8 + 4));
    put("\r\n");
    directory = position(dword(after, nt + 24 + 96 + 6 * 8));
    if (which == 6) {
        DWORD moved = dword(after, dword(after, 0x3c) + 24 + 0xe0 + 40 * 4 + 20) + 0x1c0;
        put(" moved pointer=");
        put_hex(dword(after, moved + 24));
        put("\r\n");
        put(" raw=");
        for (i = 0; i < 0x40; i += 4) {
            put_hex(dword(after, directory - 8 + i));
            put(" ");
        }
        put("\r\n");
    }
    for (i = 0; i < count; i++) {
        DWORD entry = directory + 28 * i, pointer = dword(after, entry + 24);
        put(" entry address=");
        put_hex(dword(after, entry + 20));
        put(" pointer=");
        put_hex(pointer);
        put(" first=");
        put_hex(pointer < length ? dword(after, pointer) : 0);
        put("\r\n");
    }
}

static void added_to(const char *title, const char *file) {
    HANDLE update;
    rewrite(file, before_size);
    put(title);
    put("\r\n");
    update = begin(file, 0);
    set(update, ID(10), ID(1), 0x409, "added", 5);
    finish(file, update, 0);
}

static const char LONG_DATA[] = "0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz";

void entry(void) {
    HANDLE update;
    static const unsigned short wide_name[] = {'w', '.', 'e', 'x', 'e', 0};
    static const unsigned short wide_type[] = {'w', 'i', 'd', 'e', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    {
        DWORD i;
        for (i = 0; i < sizeof(pattern); i++) {
            pattern[i] = (unsigned char)(i * 7 + 1);
        }
    }
    put("upres: start\r\n");

    put("== unchanged\r\n");
    fresh("a.exe");
    update = begin("a.exe", 0);
    finish("a.exe", update, 0);

    put("== replace and add\r\n");
    fresh("b.exe");
    update = begin("b.exe", 0);
    set(update, ID(10), "alpha", 0x409, "new", 3);
    set(update, ID(10), ID(5), 0x409, "five", 4);
    set(update, "zed", ID(2), 0x411, LONG_DATA, sizeof LONG_DATA - 1);
    set(update, ID(10), "alpha", 0x407, "de", 2);
    set(update, ID(10), ID(20), 0, "", 0);
    finish("b.exe", update, 0);

    put("== remove\r\n");
    fresh("c.exe");
    update = begin("c.exe", 0);
    set(update, ID(10), "alpha", 0x409, NULL, 0);
    set(update, ID(10), "alpha", 0x409, NULL, 0);
    set(update, ID(10), "never", 0x409, NULL, 0);
    set(update, ID(11), "alpha", 0x409, NULL, 0);
    set(update, ID(10), ID(10), 0x411, NULL, 0);
    finish("c.exe", update, 0);

    put("== delete existing\r\n");
    fresh("d.exe");
    update = begin("d.exe", 1);
    set(update, ID(10), "only", 0x409, "1234567", 7);
    set(update, ID(10), "only", 0x409, "123456789", 9);
    finish("d.exe", update, 0);

    put("== delete existing, nothing added\r\n");
    fresh("e.exe");
    update = begin("e.exe", 1);
    finish("e.exe", update, 0);

    put("== discard\r\n");
    fresh("f.exe");
    update = begin("f.exe", 0);
    set(update, ID(10), "alpha", 0x409, "x", 1);
    finish("f.exe", update, 1);

    put("== large\r\n");
    fresh("g.exe");
    update = begin("g.exe", 0);
    set(update, ID(10), "big", 0x409, pattern, 0x3001);
    finish("g.exe", update, 0);

    put("== wide\r\n");
    fresh("w.exe");
    SetLastError(MARK);
    update = BeginUpdateResourceW(wide_name, 0);
    shown("begin", update != NULL);
    SetLastError(MARK);
    shown(" update", UpdateResourceW(update, wide_type, ID(1), 0x409, "wide", 4));
    SetLastError(MARK);
    shown("end", EndUpdateResourceW(update, 0));
    after_size = read_all("w.exe", after);
    report();

    put("== errors\r\n");
    SetLastError(MARK);
    shown("begin.missing", BeginUpdateResourceA("nothing.exe", 0) != NULL);
    SetLastError(MARK);
    shown("begin.directory", BeginUpdateResourceA(".", 0) != NULL);
    SetLastError(MARK);
    shown("begin.null", BeginUpdateResourceA(NULL, 0) != NULL);
    SetLastError(MARK);
    shown("begin.empty", BeginUpdateResourceA("", 0) != NULL);
    {
        HANDLE file = CreateFileA("t.exe", 0x40000000u, 0, NULL, 2, 0x80u, NULL);
        DWORD written = 0;
        WriteFile(file, "plain text", 10, &written, NULL);
        CloseHandle(file);
    }
    SetLastError(MARK);
    shown("begin.text", BeginUpdateResourceA("t.exe", 0) != NULL);
    SetLastError(MARK);
    shown("begin.text.delete", BeginUpdateResourceA("t.exe", 1) != NULL);
    SetLastError(MARK);
    shown("update.bad", UpdateResourceA((HANDLE)0x1234, ID(10), ID(1), 0x409, "x", 1));
    SetLastError(MARK);
    shown("update.null", UpdateResourceA(NULL, ID(10), ID(1), 0x409, "x", 1));
    SetLastError(MARK);
    shown("end.bad", EndUpdateResourceA((HANDLE)0x1234, 0));
    SetLastError(MARK);
    shown("end.null", EndUpdateResourceA(NULL, 0));
    fresh("h.exe");
    update = begin("h.exe", 0);
    set(update, ID(10), ID(1), 0x409, NULL, 5);
    finish("h.exe", update, 0);
    SetLastError(MARK);
    shown("end.again", EndUpdateResourceA(update, 0));
    SetLastError(MARK);
    shown("update.after", UpdateResourceA(update, ID(10), ID(1), 0x409, "x", 1));

    put("== faults\r\n");
    fresh("j.exe");
    update = begin("j.exe", 0);
    tried("data", update, ID(10), ID(1), (const void *)0x1000, 5);
    tried("type", update, (const void *)0x20000000, ID(1), "abc", 3);
    tried("name", update, ID(10), (const void *)0x20000000, "abc", 3);
    tried("data.null", update, ID(10), ID(1), NULL, 5);
    tried("data.empty", update, ID(10), ID(1), "abc", 0);
    tried("fine", update, ID(10), ID(1), "abc", 3);
    finish("j.exe", update, 0);

    put("== hashed and language\r\n");
    fresh("k.exe");
    update = begin("k.exe", 0);
    set(update, "#12", "#13", 0x10409, "hash", 4);
    set(update, "#", "#x", 0x409, "bad", 3);
    set(update, ID(10), "", 0x409, "empty", 5);
    finish("k.exe", update, 0);

    one_delete("== delete missing name", ID(10), "never", 0x409);
    one_delete("== delete missing type", ID(11), "alpha", 0x409);
    one_delete("== delete missing language", ID(10), "alpha", 0x411);
    one_delete("== delete missing id", ID(10), ID(99), 0x409);

    put("== order\r\n");
    fresh("l.exe");
    update = begin("l.exe", 1);
    set(update, "b", "b", 0x409, "1", 1);
    set(update, "B_", "aa", 0x409, "2", 1);
    set(update, "a_", "a_", 0x409, "3", 1);
    set(update, "aA", "a0", 0x409, "4", 1);
    set(update, "a", "A[", 0x409, "5", 1);
    set(update, "a", "a", 0x409, "6", 1);
    set(update, ID(0xFFFF), ID(0), 0x409, "7", 1);
    set(update, ID(1), ID(0x7FFF), 0x409, "8", 1);
    finish("l.exe", update, 0);

    put("== remove all of a type\r\n");
    fresh("m.exe");
    update = begin("m.exe", 0);
    set(update, ID(1), "zed", 0x409, NULL, 0);
    finish("m.exe", update, 0);

    put("== overlay and checksum\r\n");
    fresh("n.exe");
    {
        DWORD nt = dword(before, 0x3c), i;
        poke(nt + 24 + 64, 0x1234);
        for (i = 0; i < 0x40; i++) {
            before[before_size + i] = (unsigned char)(i + 1);
        }
        rewrite("n.exe", before_size + 0x40);
    }
    update = begin("n.exe", 0);
    set(update, ID(10), "big", 0x409, pattern, 0x1001);
    finish("n.exe", update, 0);

    put("== shrink\r\n");
    before_size = read_all("g.exe", before);
    update = begin("g.exe", 0);
    set(update, ID(10), "big", 0x409, NULL, 0);
    finish("g.exe", update, 0);

    put("== no resources\r\n");
    fresh("o.exe");
    {
        DWORD nt = dword(before, 0x3c), header = section_of_resources();
        poke(nt + 24 + 96 + 16, 0);
        poke(nt + 24 + 96 + 20, 0);
        poke(header, 0x7a7a7a2eu);
        poke(header + 4, 0);
        rewrite("o.exe", before_size);
    }
    update = begin("o.exe", 0);
    set(update, ID(10), ID(1), 0x409, "added", 5);
    finish("o.exe", update, 0);

    put("== poisoned\r\n");
    fresh("p.exe");
    update = begin("p.exe", 0);
    set(update, ID(10), "never", 0x409, NULL, 0);
    set(update, ID(10), ID(1), 0x409, NULL, 5);
    set(update, ID(10), NULL, 0x409, "x", 1);
    set((HANDLE)0x1234, ID(10), ID(1), 0x409, "x", 1);
    ended("end.discard", update, 1);
    ended("end.again", update, 0);
    fresh("p.exe");
    update = begin("p.exe", 0);
    set(update, ID(10), "never", 0x409, NULL, 0);
    ended("end", update, 0);
    ended("end.again", update, 0);
    put("== null arguments\r\n");
    fresh("q.exe");
    update = begin("q.exe", 0);
    set(update, NULL, ID(1), 0x409, "x", 1);
    set(update, ID(10), NULL, 0x409, "x", 1);
    finish("q.exe", update, 0);

    put("== two updates\r\n");
    fresh("r.exe");
    {
        HANDLE other;
        update = begin("r.exe", 0);
        other = begin("r.exe", 0);
        set(update, ID(10), ID(1), 0x409, "first", 5);
        set(other, ID(10), ID(2), 0x409, "second", 6);
        ended("end.first", update, 0);
        ended("end.second", other, 0);
        after_size = read_all("r.exe", after);
        report();
    }

    put("== removed file\r\n");
    fresh("s.exe");
    update = begin("s.exe", 0);
    set(update, ID(10), ID(1), 0x409, "x", 1);
    SetLastError(MARK);
    shown("delete", DeleteFileA("s.exe"));
    ended("end", update, 0);
    ended("end.again", update, 0);

    put("== read only\r\n");
    fresh("u.exe");
    SetLastError(MARK);
    shown("attributes", SetFileAttributesA("u.exe", 1));
    update = begin("u.exe", 0);
    set(update, ID(10), ID(1), 0x409, "x", 1);
    ended("end", update, 0);

    put("== overlay kept size\r\n");
    fresh("v.exe");
    {
        DWORD i;
        for (i = 0; i < 0x40; i++) {
            before[before_size + i] = (unsigned char)(i + 1);
        }
        rewrite("v.exe", before_size + 0x40);
    }
    update = begin("v.exe", 0);
    finish("v.exe", update, 0);

    fresh("x.exe");
    drop_resources();
    {
        DWORD header = section_named(".reloc");
        poke(header, 0x6c65722eu);
        poke(header + 4, 0x32636fu);
    }
    added_to("== no resources, renamed reloc", "x.exe");

    fresh("y.exe");
    drop_resources();
    {
        DWORD nt = dword(before, 0x3c);
        poke(nt + 24 + 96 + 40, 0);
        poke(nt + 24 + 96 + 44, 0);
    }
    added_to("== no resources, no relocation directory", "y.exe");

    fresh("z.exe");
    {
        DWORD nt = dword(before, 0x3c);
        poke(nt + 24 + 96 + 16, 0);
        poke(nt + 24 + 96 + 20, 0);
    }
    added_to("== resources section without a directory", "z.exe");
    fresh("w.exe");
    {
        DWORD header = section_of_resources();
        poke(header, 0x7a7a7a2eu);
        poke(header + 4, 0);
    }
    added_to("== resources in a renamed section", "w.exe");

    fresh("t.exe");
    drop_resources();
    {
        /* 節の表が見出しの終わりまで埋まるまで、中身の無い節を足す。 */
        DWORD nt = dword(before, 0x3c), table = nt + 24 + (dword(before, nt + 20) & 0xFFFFu);
        DWORD count = dword(before, nt + 6) & 0xFFFFu;
        DWORD last = table + 40 * (count - 1);
        DWORD address = dword(before, last + 12) + 0x1000u;
        for (; table + 40 * (count + 1) <= dword(before, nt + 24 + 60); count++) {
            DWORD header = table + 40 * count, k;
            for (k = 0; k < 40; k += 4) {
                poke(header + k, 0);
            }
            poke(header, 0x6c69662eu);
            poke(header + 8, 0x1000u);
            poke(header + 12, address);
            poke(header + 36, 0xC0000080u);
            address += 0x1000u;
        }
        poke(nt + 6, (dword(before, nt + 6) & 0xFFFF0000u) | count);
        poke(nt + 24 + 56, address);
        put("== full section table ");
        put_hex(count);
        put("\r\n");
    }
    added_to("", "t.exe");
    fresh("t2.exe");
    {
        static const unsigned short NAME[] = {0x00e9, 0x00df, 0xff41, 0x01c6, 0x03c3, 0x03c2, 0x0131, 0x0451, 0};
        HANDLE update;
        put("== upcase\r\n");
        update = BeginUpdateResourceW(L"t2.exe", 1);
        SetLastError(MARK);
        shown(" update", UpdateResourceW(update, ID(10), NAME, 0x409, "u", 1));
        finish("t2.exe", update, 0);
    }

    fresh("s2.exe");
    {
        DWORD nt = dword(before, 0x3c), header = section_named(".reloc");
        DWORD address = dword(before, header + 12);
        HANDLE update;
        poke(header, 0x6c65722eu);
        poke(header + 4, 0x32636fu);
        poke(nt + 24 + 96 + 11 * 8, address);
        rewrite("s2.exe", before_size);
        put("== directories past the resources\r\n");
        update = begin("s2.exe", 0);
        set(update, ID(10), "grow", 0x409, pattern, 0x1001);
        finish("s2.exe", update, 0);
    }
    {
        static const DWORD ATTRIBUTES[] = {2, 4, 0x80, 0x100, 0x20};
        DWORD i;
        for (i = 0; i < 5; i++) {
            HANDLE update;
            fresh("a.exe");
            put("== attributes ");
            put_hex(ATTRIBUTES[i]);
            put("\r\n");
            SetFileAttributesA("a.exe", ATTRIBUTES[i]);
            update = begin("a.exe", 0);
            ended("end", update, 0);
            put(" after=");
            put_hex(GetFileAttributesA("a.exe"));
            put("\r\n");
            SetFileAttributesA("a.exe", 0x80);
        }
    }

    fresh("h.exe");
    {
        HANDLE update, held;
        static const DWORD SHARE[] = {0, 1, 3, 7};
        DWORD i;
        for (i = 0; i < 4; i++) {
            put("== held at begin ");
            put_hex(SHARE[i]);
            put("\r\n");
            fresh("h.exe");
            held = CreateFileA("h.exe", 0x80000000u, SHARE[i], NULL, 3, 0x80, NULL);
            update = begin("h.exe", 0);
            ended("end", update, 0);
            CloseHandle(held);
            put("== held at end ");
            put_hex(SHARE[i]);
            put("\r\n");
            fresh("h.exe");
            update = begin("h.exe", 0);
            held = CreateFileA("h.exe", 0x80000000u, SHARE[i], NULL, 3, 0x80, NULL);
            ended("end", update, 0);
            ended("end.again", update, 0);
            CloseHandle(held);
        }
        put("== hard link\r\n");
        fresh("h.exe");
        DeleteFileA("h2.exe");
        SetLastError(MARK);
        shown("link", CreateHardLinkA("h2.exe", "h.exe", NULL));
        update = begin("h.exe", 0);
        set(update, ID(10), ID(1), 0x409, "link", 4);
        ended("end", update, 0);
        put(" h=");
        put_hex(read_all("h.exe", after));
        put(" h2=");
        put_hex(read_all("h2.exe", after));
        put("\r\n");
        before_size = read_all("h2.exe", before);
        fresh_compare();
    }

    {
        char self[260];
        HANDLE update;
        put("== running\r\n");
        GetModuleFileNameA(NULL, self, sizeof(self));
        update = begin(self, 0);
        set(update, ID(10), ID(1), 0x409, "self", 4);
        ended("end", update, 0);
        ended("end.again", update, 0);
    }
    for (debug_case = 0; debug_case < 9; debug_case++) {
        debug_probe(debug_case);
    }
    {
        static const DWORD ATTRIBUTES[] = {1, 2, 4};
        DWORD i;
        for (i = 0; i < 3; i++) {
            HANDLE update;
            fresh("b.exe");
            put("== attributes set between ");
            put_hex(ATTRIBUTES[i]);
            put("\r\n");
            update = begin("b.exe", 0);
            SetFileAttributesA("b.exe", ATTRIBUTES[i]);
            ended("end", update, 0);
            ended("end.again", update, 0);
            put(" after=");
            put_hex(GetFileAttributesA("b.exe"));
            put("\r\n");
            SetFileAttributesA("b.exe", 0x80);
        }
    }

    {
        HANDLE update, file;
        DWORD written, before_times[6], after_times[6];
        put("== not a program at end\r\n");
        fresh("c.exe");
        update = begin("c.exe", 0);
        file = CreateFileA("c.exe", 0x40000000u, 0, NULL, 2, 0x80, NULL);
        WriteFile(file, "text", 4, &written, NULL);
        CloseHandle(file);
        ended("end", update, 0);
        put(" size=");
        put_hex(read_all("c.exe", after));
        put("\r\n");

        put("== times\r\n");
        fresh("d.exe");
        file = CreateFileA("d.exe", 0x40000000u, 0, NULL, 3, 0x80, NULL);
        before_times[0] = 0x11111111;
        before_times[1] = 0x01c00000;
        SetFileTime(file, before_times, NULL, before_times);
        CloseHandle(file);
        update = begin("d.exe", 0);
        set(update, ID(10), ID(1), 0x409, "time", 4);
        ended("end", update, 0);
        file = CreateFileA("d.exe", 0x80000000u, 1, NULL, 3, 0x80, NULL);
        GetFileTime(file, after_times, after_times + 2, after_times + 4);
        CloseHandle(file);
        put(" creation=");
        put_hex(after_times[1] == 0x01c00000 && after_times[0] == 0x11111111);
        put(" written.kept=");
        put_hex(after_times[5] == 0x01c00000);
        put("\r\n");
    }
    put("upres: end\r\n");
    ExitProcess(42);
}
