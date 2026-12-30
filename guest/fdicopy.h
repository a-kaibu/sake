/*
 * cabinet の FDICopy (無圧縮と MSZIP のまとまり)。
 *
 * 書庫はこのゲストが組み立てる。呼ばれた関数を順に一行ずつ書き、最後の行に `=戻り値`、ERF と、変わったときの最後のエラーを書く。
 * 書かれた中身は長さと FNV-1a の値で書く。
 */
#include "row.h"

#define CDECL __cdecl

typedef void *HMODULE;
typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef struct {
    int oper;
    int type;
    BOOL error;
} ERF;

typedef void *(CDECL *Alloc)(DWORD);
typedef void(CDECL *Free)(void *);
/* ファイルの番号は INT_PTR (番地の幅の符号つき整数)。 */
typedef __PTRDIFF_TYPE__ HF;
typedef HF(CDECL *Open)(char *, int, int);
typedef unsigned(CDECL *Read)(HF, void *, unsigned);
typedef unsigned(CDECL *Write)(HF, void *, unsigned);
typedef int(CDECL *Close)(HF);
typedef long(CDECL *Seek)(HF, long, int);

typedef void *(CDECL *Create)(Alloc, Free, Open, Read, Write, Close, Seek, int, ERF *);
typedef BOOL(CDECL *Destroy)(void *);

typedef struct {
    long cb;
    char *first;
    char *second;
    char *third;
    void *user;
    HF file;
    WORD date;
    WORD time;
    WORD attribs;
    WORD set;
    WORD cabinet;
    WORD folder;
    int error;
} NOTIFICATION;

typedef int(CDECL *Notify)(int, NOTIFICATION *);
typedef BOOL(CDECL *Copy)(void *, char *, char *, int, Notify, void *, void *);

static Create create;
static Copy copy;

static BYTE arena[0x400000];
static DWORD used;

static BYTE image[0x40000];
static DWORD image_size;
/* 開くたびに別の位置を持つファイル (番号は 5 から、閉じた番号は使い回す)。 */
#define SLOTS 8
static DWORD positions[SLOTS];
static int taken[SLOTS];
/* 名前で選ぶ書庫の組 (無ければ、どの名前も image を開く)。 */
typedef struct {
    const char *name;
    const BYTE *bytes;
    DWORD size;
} PART;
static PART parts[8];
static DWORD part_count;
static DWORD slot_part[SLOTS];
static DWORD reads_left;
static DWORD read_limit;
static int open_fails;
static DWORD opens_left = 0xffffffffu;
static DWORD allocs_left = 0xffffffffu;
static int listing_answer;
static int listed_answer;
static DWORD listings;
static int writes_short;
static int seek_fails;
static DWORD skip_mask;
static DWORD abort_at;
static int close_info_answer;
static int cabinet_info_answer;
static DWORD copies;

static void note(const char *name, DWORD value) {
    add(' ');
    add_text(name);
    add('=');
    add_number(value);
}

static void *CDECL give(DWORD size) {
    add_text("alloc");
    note("size", size);
    finish();
    if (allocs_left == 0 || size > sizeof(arena) - used) {
        return NULL;
    }
    allocs_left--;
    void *block = arena + used;
    used += (size + 15) & ~15u;
    return block;
}

static void CDECL take(void *block) {
    (void)block;
    add_text("free");
    finish();
}

static HF CDECL open_file(char *name, int flags, int mode) {
    add_text("open ");
    add_text(name);
    note("flags", (DWORD)flags);
    note("mode", (DWORD)mode);
    int slot = 0;
    while (slot < SLOTS - 1 && taken[slot]) {
        slot++;
    }
    DWORD part = 0;
    if (part_count != 0) {
        const char *base = name;
        for (const char *at = name; *at != 0; at++) {
            if (*at == '\\') {
                base = at + 1;
            }
        }
        for (; part < part_count; part++) {
            const char *left = base, *right = parts[part].name;
            while (*left != 0 && *left == *right) {
                left++;
                right++;
            }
            if (*left == *right) {
                break;
            }
        }
    }
    if (open_fails || opens_left == 0 || (part_count != 0 && part == part_count)) {
        add_text(" -> -1");
        finish();
        return -1;
    }
    opens_left--;
    taken[slot] = 1;
    positions[slot] = 0;
    slot_part[slot] = part;
    add_text(" -> ");
    add_number((DWORD)(5 + slot));
    finish();
    return 5 + slot;
}

static const BYTE *contents(HF file, DWORD *size) {
    if (part_count == 0) {
        *size = image_size;
        return image;
    }
    const PART *part = &parts[slot_part[(file - 5) % SLOTS]];
    *size = part->size;
    return part->bytes;
}

static unsigned CDECL read_file(HF file, void *buffer, unsigned count) {
    add_text("read");
    note("file", (DWORD)file);
    DWORD *position = &positions[(file - 5) % SLOTS];
    note("at", *position);
    note("count", count);
    finish();
    if (reads_left == 0) {
        return (unsigned)-1;
    }
    reads_left--;
    DWORD size;
    const BYTE *bytes = contents(file, &size);
    DWORD left = *position < size ? size - *position : 0;
    DWORD got = count < left ? count : left;
    if (got > read_limit) {
        got = read_limit;
    }
    for (DWORD at = 0; at < got; at++) {
        ((BYTE *)buffer)[at] = bytes[*position + at];
    }
    *position += got;
    return got;
}

static DWORD hash_of(const BYTE *bytes, DWORD length) {
    DWORD hash = 0x811c9dc5u;
    for (DWORD at = 0; at < length; at++) {
        hash = (hash ^ bytes[at]) * 0x01000193u;
    }
    return hash;
}

static unsigned CDECL write_file(HF file, void *buffer, unsigned count) {
    add_text("write");
    note("file", (DWORD)file);
    note("count", count);
    note("hash", hash_of(buffer, count));
    finish();
    return writes_short ? count - 1 : count;
}

static int CDECL close_file(HF file) {
    add_text("close");
    note("file", (DWORD)file);
    finish();
    if (file >= 5 && file < 5 + SLOTS) {
        taken[file - 5] = 0;
    }
    return 0;
}

static long CDECL seek_file(HF file, long offset, int origin) {
    add_text("seek");
    note("file", (DWORD)file);
    note("offset", (DWORD)offset);
    note("origin", (DWORD)origin);
    finish();
    if (seek_fails) {
        return -1;
    }
    DWORD *position = &positions[(file - 5) % SLOTS];
    DWORD size;
    contents(file, &size);
    *position = origin == 0 ? (DWORD)offset : origin == 1 ? *position + (DWORD)offset : size + (DWORD)offset;
    return (long)*position;
}

static void text(const char *name, const char *value) {
    add(' ');
    add_text(name);
    add('=');
    add_text(value == NULL ? "(null)" : value);
}

/* fdintNEXT_CABINET (kind 4) への答え方。 */
static int (*next_cabinet)(NOTIFICATION *about);

/* fdintPARTIAL_FILE (kind 1) への答え。 */
static int partial_answer;

static int CDECL told(int kind, NOTIFICATION *about) {
    add_text("notify");
    note("kind", (DWORD)kind);
    /* 初めの知らせ (kind 0) の cb・folder は決まっていない。 */
    if (kind != 0) {
        note("cb", (DWORD)about->cb);
    }
    text("1", about->first);
    text("2", about->second);
    if (kind == 0 || kind == 1 || kind == 4) {
        text("3", about->third);
    }
    if (kind == 4) {
        note("fdie", (DWORD)about->error);
    }
    note("user", (DWORD)(__SIZE_TYPE__)about->user);
    if (kind == 3) {
        note("file", (DWORD)about->file);
    }
    if (kind == 1 || kind == 2 || kind == 3) {
        note("date", about->date);
        note("time", about->time);
        note("attribs", about->attribs);
    }
    note("set", about->set);
    note("cabinet", about->cabinet);
    if (kind != 0) {
        note("folder", about->folder);
    }
    finish();
    if (kind == 4 && next_cabinet != 0) {
        return next_cabinet(about);
    }
    if (kind == 0) {
        return cabinet_info_answer;
    }
    if (kind == 1) {
        return partial_answer;
    }
    if (kind == 2) {
        DWORD index = copies++;
        if (index == abort_at) {
            return -1;
        }
        return (skip_mask >> index) & 1u ? 0 : (int)(100 + index);
    }
    if (kind == 3) {
        return close_info_answer;
    }
    if (kind == 5) {
        return listings++ == 0 ? listing_answer : listed_answer;
    }
    return 0;
}

static void put_byte(DWORD value) {
    image[image_size++] = (BYTE)value;
}

static void put_word(DWORD value) {
    put_byte(value);
    put_byte(value >> 8);
}

static void put_long(DWORD value) {
    put_word(value);
    put_word(value >> 16);
}

static void set_long(DWORD at, DWORD value) {
    image[at] = (BYTE)value;
    image[at + 1] = (BYTE)(value >> 8);
    image[at + 2] = (BYTE)(value >> 16);
    image[at + 3] = (BYTE)(value >> 24);
}

static DWORD checksum(const BYTE *bytes, DWORD length, DWORD seed) {
    DWORD sum = seed;
    while (length >= 4) {
        sum ^= (DWORD)bytes[0] | (DWORD)bytes[1] << 8 | (DWORD)bytes[2] << 16 | (DWORD)bytes[3] << 24;
        bytes += 4;
        length -= 4;
    }
    DWORD rest = 0;
    if (length == 3) {
        rest |= (DWORD)*bytes++ << 16;
    }
    if (length >= 2) {
        rest |= (DWORD)*bytes++ << 8;
    }
    if (length >= 1) {
        rest |= (DWORD)*bytes;
    }
    return sum ^ rest;
}

typedef struct {
    DWORD folder;
    DWORD offset;
    DWORD size;
    const char *name;
    DWORD attribs;
} FILE_PLAN;

typedef struct {
    DWORD type;
    DWORD blocks;
    DWORD sizes[4];
} FOLDER_PLAN;

/* 展開後の中身。まとまりごとに違う。 */
static BYTE plain(DWORD folder, DWORD at) {
    return (BYTE)(at * 7 + (at >> 8) + folder * 91);
}

#define CK_STORED 1 /* MSZIP (中の DEFLATE は圧縮しないブロック) */
/* MSZIP のまとまり (中身は圧縮した DEFLATE)。二つ目のブロックは一つ目を辞書にする。中身は plain(0, ..) の 0x9000 バイト。 */
#define CK_PACKED 0x101
static const BYTE PACKED_FIRST[] = {
    229, 213, 83, 146, 29, 0, 20, 69, 209, 182, 109, 219, 86, 218, 182, 109, 91, 73, 218, 138, 109, 219, 182, 109,
    219, 182, 109, 219, 152, 194, 251, 72, 165, 146, 222, 19, 184, 31, 251, 158, 170, 37, 36, 169, 160, 174, 103, 106,
    227, 236, 25, 16, 30, 151, 154, 83, 92, 85, 215, 218, 115, 192, 240, 113, 83, 231, 44, 94, 181, 113, 199, 254,
    99, 103, 175, 220, 126, 244, 242, 195, 119, 81, 25, 101, 45, 67, 11, 123, 55, 159, 224, 168, 196, 140, 252, 178,
    78, 141, 93, 251, 12, 30, 53, 113, 198, 252, 101, 107, 183, 236, 62, 116, 242, 194, 245, 123, 79, 223, 124, 254,
    37, 33, 175, 166, 107, 98, 237, 228, 225, 31, 22, 155, 146, 93, 84, 89, 219, 210, 163, 255, 176, 177, 83, 102,
    47, 90, 185, 97, 251, 190, 163, 103, 46, 223, 122, 248, 226, 253, 55, 17, 105, 37, 77, 3, 115, 59, 87, 239,
    160, 200, 132, 244, 188, 210, 142, 13, 93, 122, 15, 26, 57, 97, 250, 188, 165, 107, 54, 239, 58, 120, 226, 252,
    181, 187, 79, 94, 127, 250, 41, 46, 167, 170, 99, 108, 229, 232, 238, 23, 26, 147, 156, 85, 88, 81, 211, 220,
    189, 223, 208, 49, 147, 103, 45, 92, 177, 126, 219, 222, 35, 167, 47, 221, 124, 240, 252, 221, 87, 97, 41, 69,
    13, 125, 51, 91, 23, 175, 192, 136, 248, 180, 220, 146, 234, 250, 182, 94, 3, 71, 140, 159, 54, 119, 201, 234,
    77, 59, 15, 28, 63, 119, 245, 206, 227, 87, 31, 127, 136, 201, 170, 104, 27, 89, 58, 116, 240, 13, 137, 78,
    202, 44, 40, 239, 220, 212, 173, 239, 144, 209, 147, 102, 46, 88, 190, 110, 235, 158, 195, 167, 46, 222, 184, 255,
    236, 237, 151, 63, 118, 72, 232, 255, 12, 249, 239, 125, 228, 239, 134, 108, 199, 211, 22, 40, 100, 59, 158, 182,
    64, 33, 219, 241, 180, 5, 10, 217, 142, 167, 45, 80, 72, 56, 127, 66, 112, 254, 132, 225, 252, 137, 192, 249,
    19, 133, 243, 39, 6, 231, 79, 28, 206, 159, 4, 156, 63, 73, 56, 127, 82, 112, 254, 164, 225, 252, 201, 192,
    249, 147, 133, 243, 39, 7, 231, 79, 30, 206, 159, 2, 156, 63, 69, 56, 127, 74, 112, 254, 148, 225, 252, 169,
    192, 249, 83, 133, 243, 167, 6, 231, 79, 29, 206, 159, 6, 156, 63, 77, 56, 127, 90, 112, 254, 180, 225, 252,
    233, 192, 249, 211, 133, 243, 167, 7, 231, 79, 31, 206, 159, 1, 156, 63, 67, 56, 127, 70, 112, 254, 140, 225,
    252, 153, 192, 249, 51, 133, 243, 103, 6, 231, 207, 28, 206, 159, 5, 156, 63, 75, 56, 127, 86, 112, 254, 172,
    225, 252, 217, 192, 249, 179, 133, 243, 103, 7, 231, 207, 30, 206, 159, 3, 156, 63, 71, 56, 127, 78, 112, 254,
    156, 225, 252, 185, 192, 249, 115, 133, 243, 231, 6, 231, 175, 3, 156, 63, 119, 56, 127, 30, 112, 254, 60, 225,
    252, 121, 193, 249, 243, 134, 243, 231, 3, 231, 207, 23, 206, 159, 31, 156, 63, 127, 56, 127, 1, 112, 254, 2,
    225, 252, 5, 193, 249, 11, 134, 243, 23, 2, 231, 47, 20, 206, 95, 24, 156, 191, 112, 56, 127, 17, 112, 254,
    34, 225, 252, 69, 193, 249, 139, 134, 243, 23, 3, 231, 47, 22, 206, 95, 28, 156, 191, 120, 56, 127, 9, 112,
    254, 18, 225, 252, 37, 193, 249, 75, 134, 243, 151, 2, 231, 47, 21, 206, 95, 26, 156, 191, 116, 56, 127, 25,
    112, 254, 50, 225, 252, 101, 193, 249, 203, 134, 243, 151, 3, 231, 47, 23, 206, 95, 30, 156, 191, 124, 56, 127,
    5, 112, 254, 10, 225, 252, 21, 193, 249, 43, 134, 243, 87, 2, 231, 175, 20, 206, 95, 25, 156, 191, 114, 56,
    127, 21, 112, 254, 42, 225, 252, 85, 193, 249, 171, 134, 243, 215, 17, 206, 95, 39, 56, 127, 157, 225, 252, 213,
    192, 249, 171, 133, 243, 87, 7, 231, 175, 30, 206, 95, 3, 156, 191, 70, 56, 127, 77, 112, 254, 154, 225, 252,
    181, 192, 249, 107, 133, 243, 215, 246, 27,
};
static const BYTE PACKED_SECOND[] = {
    229, 213, 7, 1, 192, 32, 0, 0, 160, 220, 254, 239, 22, 219, 32, 80, 2, 188, 191, 128, 247, 23, 241, 254,
    18, 222, 95, 198, 251, 43, 120, 127, 21, 239, 175, 225, 253, 117, 188, 191, 129, 247, 55, 241, 254, 22, 222, 223,
    198, 251, 59, 120, 127, 23, 239, 239, 195, 251, 251, 31,
};

/* 予備の場所の大きさ (見出し・まとまり・ブロック) と、前と次の書庫の名前。 */
static DWORD header_reserve;
static DWORD folder_reserve;
static DWORD data_reserve;
static int chained;

static void put_name(const char *name) {
    while (*name != 0) {
        put_byte((BYTE)*name++);
    }
    put_byte(0);
}

static void put_filler(DWORD count) {
    while (count-- > 0) {
        put_byte(0xEE);
    }
}

#define BAD_SUM 1u
#define NO_SUM 2u

static DWORD sum_mode;

__attribute__((unused)) static void build(const FOLDER_PLAN *folders, DWORD folder_count, const FILE_PLAN *files, DWORD file_count) {
    image_size = 0;
    put_long(0x4643534d);
    put_long(0);
    put_long(0); /* 大きさ */
    put_long(0);
    put_long(0); /* 最初のファイルの位置 */
    put_long(0);
    put_word(0x0103);
    put_word(folder_count);
    put_word(file_count);
    int reserved = header_reserve + folder_reserve + data_reserve != 0;
    put_word((chained ? 3 : 0) | (reserved ? 4 : 0));
    put_word(0x1234);
    put_word(chained ? 2 : 0);
    if (reserved) {
        put_word(header_reserve);
        put_byte(folder_reserve);
        put_byte(data_reserve);
        put_filler(header_reserve);
    }
    if (chained) {
        put_name("before.cab");
        put_name("Disk 1");
        put_name("after.cab");
        put_name("Disk 3");
    }
    DWORD folder_at = image_size;
    for (DWORD at = 0; at < folder_count; at++) {
        put_long(0);
        put_word(folders[at].blocks);
        put_word(folders[at].type & 0xff);
        put_filler(folder_reserve);
    }
    set_long(16, image_size);
    for (DWORD at = 0; at < file_count; at++) {
        put_long(files[at].size);
        put_long(files[at].offset);
        put_word(files[at].folder);
        put_word(0x2c21);
        put_word(0x6000 + at);
        put_word(files[at].attribs);
        for (const char *name = files[at].name; *name != 0; name++) {
            put_byte((BYTE)*name);
        }
        put_byte(0);
    }
    for (DWORD folder = 0; folder < folder_count; folder++) {
        set_long(folder_at + folder * (8 + folder_reserve), image_size);
        DWORD made = 0;
        for (DWORD block = 0; block < folders[folder].blocks; block++) {
            DWORD size = folders[folder].sizes[block];
            DWORD zipped = folders[folder].type == CK_STORED;
            DWORD start = image_size;
            DWORD packed = folders[folder].type == CK_PACKED;
            DWORD packed_size = block == 0 ? sizeof(PACKED_FIRST) : sizeof(PACKED_SECOND);
            put_long(0);
            put_word(packed ? packed_size + 2 : zipped ? size + 7 : size);
            put_word(size);
            put_filler(data_reserve);
            if (packed) {
                put_byte('C');
                put_byte('K');
                for (DWORD at = 0; at < packed_size; at++) {
                    put_byte(block == 0 ? PACKED_FIRST[at] : PACKED_SECOND[at]);
                }
                made += size;
                size = 0;
            }
            if (zipped) {
                put_byte('C');
                put_byte('K');
                put_byte(1); /* 最後の、圧縮しないブロック */
                put_word(size);
                put_word(~size);
            }
            for (DWORD at = 0; at < size; at++) {
                put_byte(plain(folder, made++));
            }
            DWORD data = image_size - start - 8 - data_reserve;
            DWORD sum = checksum(image + start + 4, 4 + data_reserve, checksum(image + start + 8 + data_reserve, data, 0));
            set_long(start, sum_mode == NO_SUM ? 0 : sum_mode == BAD_SUM && block == 1 ? sum ^ 1 : sum);
        }
    }
    set_long(8, image_size);
}

static ERF erf;
static void *handle;
static char cabinet_name[16] = "a.cab";
static char cabinet_path[] = "c:\\dir\\";

static void defaults(void) {
    reads_left = 0xffffffffu;
    read_limit = 0xffffffffu;
    open_fails = 0;
    opens_left = 0xffffffffu;
    allocs_left = 0xffffffffu;
    listing_answer = 0;
    listed_answer = 0;
    writes_short = 0;
    seek_fails = 0;
    skip_mask = 0;
    abort_at = 0xffffffffu;
    close_info_answer = 1;
    cabinet_info_answer = 0;
    sum_mode = 0;
    header_reserve = 0;
    folder_reserve = 0;
    data_reserve = 0;
    chained = 0;
}

static int copy_flags;
static void *decrypt_with;

static void run(const char *name) {
    add_text("== ");
    add_text(name);
    finish();
    copies = 0;
    listings = 0;
    for (int slot = 0; slot < SLOTS; slot++) {
        taken[slot] = 0;
    }
    erf.oper = 9;
    erf.type = 9;
    erf.error = 9;
    SetLastError(MARK);
    BOOL done = copy(handle, cabinet_name, cabinet_path, copy_flags, told, decrypt_with, (void *)0x55);
    DWORD error = GetLastError();
    add_text("=");
    add_number((DWORD)done);
    add_text(" erf=");
    add_number((DWORD)erf.oper);
    add(' ');
    add_number((DWORD)erf.type);
    add(' ');
    add_number((DWORD)erf.error);
    add_error(error);
    finish();
}

static const FILE_PLAN TWO[] = {{0, 0, 100, "one.txt", 0x20}, {0, 100, 50, "two\\deep.bin", 0x41}};
static const FOLDER_PLAN SMALL[] = {{0, 1, {150}}};
static const FOLDER_PLAN SMALL_ZIP[] = {{CK_STORED, 1, {150}}};
/* 二つのまとまりと、ブロックをまたぐファイル。 */
static const FOLDER_PLAN SPLIT[] = {{0, 3, {0x8000, 0x8000, 100}}, {CK_STORED, 2, {0x8000, 10}}};
static const FILE_PLAN MANY[] = {
    {0, 0, 10, "a", 0},
    {0, 10, 0x8000, "b", 0},
    {0, 0x800a, 0x805a, "c", 0},
    {1, 0, 0x8005, "d", 0},
    {1, 0x8005, 5, "e", 0},
};
static const FILE_PLAN BACK[] = {{0, 0x9000, 16, "later", 0}, {0, 16, 16, "earlier", 0}, {0, 16, 16, "again", 0}};
static const FILE_PLAN EMPTY[] = {{0, 0, 0, "empty", 0}, {0, 0, 4, "four", 0}};
static const FILE_PLAN BEYOND[] = {{0, 140, 20, "beyond", 0}};
static const FILE_PLAN NO_FOLDER[] = {{3, 0, 4, "lost", 0}};
/* 上と同じ形を、小さなブロックで。 */
static const FOLDER_PLAN LITTLE[] = {{0, 3, {0x100, 0x100, 100}}, {CK_STORED, 2, {0x100, 10}}};
static const FILE_PLAN FEW[] = {
    {0, 0, 10, "a", 0},
    {0, 10, 0x100, "b", 0},
    {0, 0x10a, 0x15a, "c", 0},
    {1, 0, 0x105, "d", 0},
    {1, 0x105, 5, "e", 0},
};
