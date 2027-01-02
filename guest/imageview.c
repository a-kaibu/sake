/*
 * DLL を像として写像する CreateFileMappingW (PAGE_READONLY | SEC_IMAGE) と、dbghelp の ImageNtHeader を確かめる
 * ゲスト。Notepad++ は plugins の DLL をこう写像して、ImageNtHeader で機械の種類を読む。
 *
 * 資源の DLL (guest/imagedll.c) を img.bin へ書き出して像として写像し、見出し、節の置き場と中身、VirtualQuery の
 * 答え、書く見え方、PE でないファイルを書く。アドレスは書かず、見え方の先頭からの差だけを書く。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);
IMPORT HANDLE WINAPI CreateFileW(LPCWSTR name, DWORD access, DWORD share, void *security, DWORD create, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI DeleteFileW(LPCWSTR name);
IMPORT void *WINAPI VirtualAlloc(void *address, SIZE_T size, DWORD kind, DWORD protect);
IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, LPCWSTR name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *base);
IMPORT SIZE_T WINAPI VirtualQuery(const void *address, void *info, SIZE_T size);
IMPORT HANDLE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT void *WINAPI ImageNtHeader(void *base);

#define MARK 1234u
#define INVALID ((HANDLE)(__INTPTR_TYPE__)-1)

typedef struct {
    void *base;
    void *allocation;
    DWORD allocation_protect;
#ifdef _WIN64
    DWORD partition;
#endif
    SIZE_T size;
    DWORD state;
    DWORD protect;
    DWORD type;
} INFO;

static unsigned char file_bytes[65536];
/* file_bytes の、再配置の場所だけを見え方の値にしたもの。 */
static unsigned char expected[65536];

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put("  ");
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static DWORD word(const unsigned char *p) {
    return (DWORD)p[0] | (DWORD)p[1] << 8;
}

static DWORD dword(const unsigned char *p) {
    return word(p) | word(p + 2) << 16;
}

static void save(LPCWSTR name, const void *bytes, DWORD size) {
    DWORD done = 0;
    HANDLE file = CreateFileW(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, bytes, size, &done, NULL);
    CloseHandle(file);
}

/* 見出しの ImageBase が見え方の先頭か。 */
static int low_image_base(const unsigned char *view) {
    const unsigned char *optional = view + dword(view + 0x3C) + 24;
    __UINTPTR_TYPE__ base = dword(optional + 28);
    if (word(optional) == 0x20B) {
        base = (__UINTPTR_TYPE__)((unsigned long long)dword(optional + 24) | (unsigned long long)dword(optional + 28) << 32);
    }
    return base == (__UINTPTR_TYPE__)view;
}

static void region(const char *name, const void *at, const unsigned char *view) {
#ifdef _WIN64
    /* x64 の MEMORY_BASIC_INFORMATION は形が違うので、見え方の権限は 32 ビット版の記録で確かめる。 */
    (void)name;
    (void)at;
    (void)view;
#else
    INFO info;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    value("query", VirtualQuery(at, &info, sizeof info) != 0);
    value("base", (DWORD)((const unsigned char *)info.base - view));
    value("allocation", (DWORD)((const unsigned char *)info.allocation - view));
    value("allocation_protect", info.allocation_protect);
    value("size", (DWORD)info.size);
    value("state", info.state);
    value("protect", info.protect);
    value("type", info.type);
#endif
}

static HANDLE map_file(LPCWSTR name, DWORD protect) {
    HANDLE file = CreateFileW(name, 0x80000000u, 1, NULL, 3, 0x80, NULL);
    HANDLE mapping;
    SetLastError(MARK);
    mapping = CreateFileMappingW(file, NULL, protect, 0, 0, NULL);
    value("mapping", mapping != NULL);
    CloseHandle(file);
    SetLastError(MARK);
    return mapping;
}

/* 再配置の表の番地が、見え方の先頭へ直っているか (moved)、ファイルのままか (kept) を数える。 */
static void relocations(const unsigned char *view, unsigned char *patched) {
    const unsigned char *nt = file_bytes + dword(file_bytes + 0x3C);
    const unsigned char *optional = nt + 24;
    const unsigned char *section = optional + word(nt + 20);
    DWORD wide = word(optional) == 0x20B;
    DWORD preferred = dword(optional + (wide ? 24 : 28));
    DWORD table = dword(optional + (wide ? 112 : 96) + 5 * 8);
    DWORD table_size = dword(optional + (wide ? 112 : 96) + 5 * 8 + 4);
    DWORD total = 0, moved = 0, kept = 0, done = 0, i, j;
    for (i = 0; i < word(nt + 6); i++) {
        const unsigned char *s = section + 40 * i;
        if (table >= dword(s + 12) && table < dword(s + 12) + dword(s + 16)) {
            const unsigned char *at = file_bytes + dword(s + 20) + (table - dword(s + 12));
            while (done < table_size) {
                DWORD page = dword(at + done);
                DWORD length = dword(at + done + 4);
                for (j = 8; j < length; j += 2) {
                    DWORD entry = word(at + done + j);
                    DWORD rva, k;
                    if (entry >> 12 != (wide ? 10u : 3u)) {
                        continue;
                    }
                    rva = page + (entry & 0xFFF);
                    for (k = 0; k < word(nt + 6); k++) {
                        const unsigned char *t = section + 40 * k;
                        if (rva >= dword(t + 12) && rva < dword(t + 12) + dword(t + 16)) {
                            DWORD old = dword(file_bytes + dword(t + 20) + (rva - dword(t + 12)));
                            DWORD now = dword(view + rva);
                            /* 64bit の番地は下の 32bit だけを比べる (望む基底の下の 32bit を引く)。 */
                            total++;
                            if (patched != NULL) {
                                DWORD b;
                                for (b = 0; b < (wide ? 8u : 4u); b++) {
                                    patched[dword(t + 20) + (rva - dword(t + 12)) + b] = view[rva + b];
                                }
                            }
                            moved += now == old - preferred + (DWORD)(__UINTPTR_TYPE__)view;
                            kept += now == old;
                        }
                    }
                }
                done += length;
            }
        }
    }
    if (patched == NULL) {
        value("relocations", total);
        value("moved", moved);
        value("kept", kept);
    }
}

/* 書く属性の節に書けるかと、書いた後の VirtualQuery。 */
static void write_data(unsigned char *view) {
    const unsigned char *nt = view + dword(view + 0x3C);
    const unsigned char *section = nt + 24 + word(nt + 20);
    DWORD i;
    for (i = 0; i < word(nt + 6); i++) {
        const unsigned char *s = section + 40 * i;
        if (dword(s + 36) & 0x80000000u) {
            DWORD rva = dword(s + 12);
            volatile unsigned char *at = view + rva;
            unsigned char first = at[0];
            at[0] = (unsigned char)(first + 1);
            value("written", at[0] == (unsigned char)(first + 1));
            region("written_region", view + rva, view);
            return;
        }
    }
}

static void part(const char *name, HANDLE mapping, DWORD access, DWORD low, SIZE_T size) {
    const unsigned char *view = MapViewOfFile(mapping, access, 0, low, size);
    put(name);
    put(":\r\n");
    value("view", view != NULL);
    if (view != NULL) {
        region("start", view, view);
        value("unmapped", UnmapViewOfFile(view));
    }
}

/* 像を置いている間のファイルを、書くために開く・消す。 */
static void held_file(void) {
    HANDLE file = CreateFileW(L"img.bin", 0x40000000u, 3, NULL, 3, 0x80, NULL);
    value("write_open", file != INVALID);
    if (file != INVALID) {
        value("write_closed", CloseHandle(file));
    }
    value("deleted", DeleteFileW(L"img.bin"));
}

/* 大きさ 1 の見え方が置く範囲、外して置き直したとき・別の写像の番地。 */
static void again(HANDLE mapping, const unsigned char *first) {
    const unsigned char *view;
    HANDLE other;
    view = MapViewOfFile(mapping, 4, 0, 0, 0);
    value("remapped_same", view == first);
    value("remapped_image_base_is_view", view != NULL && low_image_base(view));
    if (view != NULL) {
        value("remapped_unmapped", UnmapViewOfFile(view));
    }
    other = map_file(L"img.bin", 0x1000002u);
    view = MapViewOfFile(other, 4, 0, 0, 0);
    value("other_same", view == first);
    value("other_image_base_is_view", view != NULL && low_image_base(view));
    if (view != NULL) {
        value("other_unmapped", UnmapViewOfFile(view));
    }
    value("other_closed", CloseHandle(other));
    value("first_closed", CloseHandle(mapping));
    held_file();
}


/* ImageNtHeader が断るもの。 */
static void headers(void) {
    static unsigned char fake[0x1000];
    SetLastError(MARK);
    put("headers:\r\n");
    value("null", ImageNtHeader(NULL) != NULL);
    value("zeros", ImageNtHeader(fake) != NULL);
    fake[0] = 'M';
    fake[1] = 'Z';
    fake[0x3C] = 0x80;
    value("no_signature", ImageNtHeader(fake) != NULL);
    fake[0x80] = 'P';
    fake[0x81] = 'E';
    value("signature", (DWORD)((unsigned char *)ImageNtHeader(fake) - fake));
    fake[0x3D] = 0xFF;
    fake[0x3E] = 0xFF;
    fake[0x3F] = 0xFF;
    value("far", ImageNtHeader(fake) != NULL);
}

static void look(const unsigned char *view, DWORD file_size) {
    const unsigned char *nt = view + dword(view + 0x3C);
    const unsigned char *optional = nt + 24;
    const unsigned char *section = optional + word(nt + 20);
    DWORD sections = word(nt + 6);
    DWORD headers = dword(optional + 60);
    DWORD i, j;
    const unsigned char *header;
    value("magic", word(view));
    value("machine", word(nt + 4));
    value("sections", sections);
    value("image_size", dword(optional + 56));
    value("headers_size", headers);
    value("image_base_is_view", low_image_base(view));
    value("file_size", file_size);
    header = ImageNtHeader((void *)view);
    value("nt_header", (DWORD)(header - view));
    /* ImageBase の欄は見え方の番地なので (image_base_is_view で確かめる)、そこは数えない。 */
    {
        DWORD base_at = (DWORD)(optional - view) + (word(optional) == 0x20B ? 24u : 28u);
        DWORD base_end = (DWORD)(optional - view) + 32u;
        DWORD differ = 0;
        for (i = 0; i < headers; i++) {
            differ += (i < base_at || i >= base_end) && view[i] != file_bytes[i];
        }
        value("headers_differ", differ);
    }
    /* 再配置の場所の値は見え方の番地で変わるので、そこは数えない (moved で確かめる)。 */
    for (j = 0; j < file_size && j < sizeof expected; j++) {
        expected[j] = file_bytes[j];
    }
    relocations(view, expected);
    for (i = 0; i < sections; i++) {
        const unsigned char *s = section + 40 * i;
        DWORD virtual_size = dword(s + 8);
        DWORD rva = dword(s + 12);
        DWORD raw_size = dword(s + 16);
        DWORD raw = dword(s + 20);
        DWORD different = 0, tail = 0;
        char name[9];
        for (j = 0; j < 8; j++) {
            name[j] = (char)s[j];
        }
        name[8] = 0;
        put("section ");
        put(name);
        put(":\r\n");
        /* 節の中身の後ろも、ファイルの生の中身の終わりまでは写り、その後ろは 0。 */
        for (j = 0; j < raw_size && j < ((virtual_size + 0xFFF) & ~0xFFFu); j++) {
            different += view[rva + j] != expected[raw + j];
        }
        for (j = raw_size; j < ((virtual_size + 0xFFF) & ~0xFFFu); j++) {
            tail += view[rva + j] != 0;
        }
        value("rva", rva);
        value("different", different);
        value("tail_nonzero", tail);
        region("region", view + rva, view);
    }
}

void entry(void) {
    HANDLE info, mapping;
    const unsigned char *bytes, *view, *second;
    DWORD size, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imageview: start\r\n");
    info = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    size = SizeofResource(NULL, info);
    bytes = LockResource(LoadResource(NULL, info));
    for (i = 0; i < size && i < sizeof file_bytes; i++) {
        file_bytes[i] = bytes[i];
    }
    /* 望む基底を先に取り、像がどこに置かれても望む基底でないようにする。 */
    VirtualAlloc((void *)(__UINTPTR_TYPE__)0x10000000u, 0x10000, 0x2000, 1);
    save(L"img.bin", bytes, size);
    save(L"text.bin", "not an image", 12);
    put("image:\r\n");
    mapping = map_file(L"img.bin", 0x1000002u);
    view = MapViewOfFile(mapping, 4, 0, 0, 0);
    value("view", view != NULL);
    if (view != NULL) {
        look(view, size);
        region("headers", view, view);
        value("module", GetModuleHandleW(L"img.bin") != NULL);
        relocations(view, NULL);
        held_file();
        second = MapViewOfFile(mapping, 4, 0, 0, 0);
        value("second", second != NULL);
        value("second_same", second == view);
        if (second != NULL) {
            value("second_image_base_is_view", low_image_base(second));
            relocations(second, NULL);
            value("second_unmapped", UnmapViewOfFile(second));
        }
        value("write_view", MapViewOfFile(mapping, 2, 0, 0, 0) != NULL);
        write_data((unsigned char *)view);
        part("offset", mapping, 4, 0x10000, 0);
        part("too_long", mapping, 4, 0, 0x100000);
        part("copy", mapping, 1, 0, 0);
        part("execute", mapping, 0x24, 0, 0);
        value("closed", CloseHandle(mapping));
        value("magic_after_close", word(view));
        value("unmapped", UnmapViewOfFile(view));
        again(map_file(L"img.bin", 0x1000002u), view);
    }
    headers();
    put("text:\r\n");
    map_file(L"text.bin", 0x1000002u);
    put("imageview: end\r\n");
    ExitProcess(42);
}
