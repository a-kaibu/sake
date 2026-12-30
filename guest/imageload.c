/*
 * ImageLoad・ImageUnload (imagehlp)。LOADED_IMAGE の欄、ファイルを探す場所、失敗のエラー、写しの保護と後始末。
 * 番地は写しの先頭からの位置で書き、機械ごとに違うフォルダーの道筋は末尾の名前だけを書く。
 */
#include "out.h"

typedef struct LINKS {
    struct LINKS *next, *previous;
} LINKS;

typedef struct {
    char *module_name;
    HANDLE file;
    unsigned char *mapped;
    unsigned char *headers;
    unsigned char *last_section;
    DWORD section_count;
    unsigned char *sections;
    DWORD characteristics;
    unsigned char system_image, dos_image, read_only, version;
    LINKS links;
    DWORD size_of_image;
} LOADED_IMAGE;

typedef struct {
    void *base, *allocation;
    DWORD allocation_protect;
    SIZE_T size;
    DWORD state, protect, type;
} MEMORY_INFO;

IMPORT LOADED_IMAGE *WINAPI ImageLoad(LPCSTR name, LPCSTR path);
IMPORT BOOL WINAPI ImageUnload(LOADED_IMAGE *image);
IMPORT SIZE_T WINAPI VirtualQuery(const void *address, MEMORY_INFO *info, SIZE_T length);

/* 道筋は、区切りがあれば末尾の名前だけを書く。 */
static void tail(const char *name, const char *path) {
    const char *last = path, *at;
    int full = 0;
    for (at = path; *at != 0; at++) {
        if (*at == '\\') {
            last = at + 1;
            full = 1;
        }
    }
    put(name);
    put(full ? "=...\\[" : "=[");
    put(last);
    put("]\r\n");
}

static void region(const char *name, const void *address) {
#ifdef _WIN64
    /* sake は x64 の VirtualQuery を持たないので、写しの属性は 32 ビットのゲストで確かめる。 */
    (void)name;
    (void)address;
#else
    MEMORY_INFO info;
    put(name);
    put("\r\n");
    VirtualQuery(address, &info, sizeof info);
    line(" state", info.state);
    if (info.state != 0x10000) {
        line(" protect", info.protect);
        line(" type", info.type);
        line(" from base", (DWORD)((const unsigned char *)address - (const unsigned char *)info.allocation));
    }
#endif
}

static LOADED_IMAGE *load(const char *name, const char *path, DWORD copied) {
    LOADED_IMAGE *image;
    put("load ");
    /* ドライブから書いた道筋は機械ごとに違う。 */
    put(name[0] != 0 && name[1] == ':' ? "(full path)" : name);
    put(" path=");
    put(path == NULL ? "(null)" : path);
    put("\r\n");
    SetLastError(0x1234);
    image = ImageLoad(name, path);
    line(" ok", image != NULL);
    line(" error", GetLastError());
    if (image == NULL) {
        return NULL;
    }
    tail(" module", image->module_name);
    if (copied != 0) {
        line(" file", image->file == (HANDLE)-1 ? 0xFFFFFFFF : image->file == NULL ? 0 : 1);
        line(" mapped low", (DWORD)(SIZE_T)image->mapped & 0xFFFF);
        line(" headers", (DWORD)(image->headers - image->mapped));
        line(" last section", image->last_section == NULL ? 0xFFFFFFFF : (DWORD)(image->last_section - image->mapped));
        line(" count", image->section_count);
        line(" sections", (DWORD)(image->sections - image->mapped));
        line(" characteristics", image->characteristics);
        line(" system", image->system_image);
        line(" dos", image->dos_image);
        line(" read only", image->read_only);
        line(" version", image->version);
        line(" links next self", image->links.next == &image->links);
        line(" links previous self", image->links.previous == &image->links);
        line(" links next null", image->links.next == NULL);
        /* コンパイラで自分のファイルの長さが変わる。実際に写した長さと、
         * PE ヘッダーの SizeOfImage のどちらに等しいかを別々に確かめる。 */
        line(" size matches copy", image->size_of_image == copied);
        line(" size matches", image->size_of_image == *(DWORD *)(image->headers + 24 + 56));
    }
    return image;
}

static void unload(LOADED_IMAGE *image) {
    if (image == NULL) {
        return;
    }
    SetLastError(0x1234);
    line(" unload", (DWORD)ImageUnload(image));
    line(" error", GetLastError());
}

typedef unsigned short WCHAR;
IMPORT DWORD WINAPI SearchPathA(LPCSTR places, LPCSTR name, LPCSTR extension, DWORD room, char *buffer, char **part);
IMPORT DWORD WINAPI SearchPathW(const WCHAR *places, const WCHAR *name, const WCHAR *extension, DWORD room, WCHAR *buffer,
                                WCHAR **part);

/* ImageLoad がファイルを探すのに使う SearchPath の、見つけた名前の部分。道筋の長さは場所で変わるので、長さは部分だけを書く。 */
static void search(const char *name, const WCHAR *wide) {
    static const WCHAR exe[] = {'.', 'e', 'x', 'e', 0};
    char found[260], *part = found;
    WCHAR wide_found[260], *wide_part = wide_found;
    DWORD got;
    put("search ");
    put(name);
    put("\r\n");
    SetLastError(0x1234);
    got = SearchPathA(NULL, name, ".exe", 260, found, &part);
    line(" ok", got != 0);
    if (got != 0) {
        put(" part=[");
        put(part);
        put("]\r\n");
    } else {
        line(" error", GetLastError());
    }
    SetLastError(0x1234);
    got = SearchPathW(NULL, wide, exe, 260, wide_found, &wide_part);
    line(" wide ok", got != 0);
    if (got != 0) {
        DWORD rest = 0;
        while (wide_part[rest] != 0) {
            rest++;
        }
        line(" wide part length", rest);
    } else {
        line(" wide error", GetLastError());
        line(" wide part null", wide_part == NULL);
    }
}

static void delete_file(const char *name) {
    SetLastError(0x1234);
    line(" delete", (DWORD)DeleteFileA(name));
    line(" error", GetLastError());
}

/* 読み込んでいる間の、ハンドルと、ファイルの消し方と書き込み。 */
static void held(void) {
    LOADED_IMAGE *a, *b, *c;
    HANDLE writer;
    a = load("ilplug.dll", NULL, 0);
    if (a == NULL) {
        return;
    }
    line(" file type", GetFileType(a->file));
    line(" size", a->size_of_image == GetFileSize(a->file, NULL));
    SetLastError(0x1234);
    writer = CreateFileA("ilplug.dll", 0x40000000, 7, NULL, 3, 0x80, NULL);
    line(" write open", writer != (HANDLE)-1);
    line(" error", GetLastError());
    if (writer != (HANDLE)-1) {
        CloseHandle(writer);
    }
    /* 読み込み済みとみなす名前。 */
    b = load("ILPLUG.DLL", NULL, 0);
    line(" same struct", b == a);
    if (b != a) {
        unload(b);
    }
    b = load(".\\ilplug.dll", NULL, 0);
    line(" same struct", b == a);
    if (b != a) {
        unload(b);
    }
    c = load("il.bin", NULL, 0);
    if (c != NULL) {
        line(" a next c", a->links.next == &c->links);
        line(" a previous c", a->links.previous == &c->links);
        line(" c next a", c->links.next == &a->links);
        line(" c previous a", c->links.previous == &a->links);
        line(" a previous is c next", a->links.previous == c->links.next);
        line(" a next is c previous", a->links.next == c->links.previous);
    }
    unload(a);
    if (c != NULL) {
        line(" c alone", c->links.next == c->links.previous);
        {
            HANDLE file = c->file;
            unload(c);
            SetLastError(0x1234);
            line(" closed type", GetFileType(file));
            line(" error", GetLastError());
        }
    }
    /* 探して見つけた名前は、道筋全部で覚える。 */
    a = load("ilapp", NULL, 0);
    if (a != NULL) {
        b = load("ilapp", NULL, 0);
        line(" same struct", b == a);
        if (b != a) {
            unload(b);
        }
        c = load(a->module_name, NULL, 0);
        line(" same struct", c == a);
        if (c != a) {
            unload(c);
        }
        unload(a);
    }
    unload(load("ilplug.dll", "nowhere", 0));
    delete_file("ilplug.dll");
}

static DWORD copy(const char *from, const char *to) {
    static char bytes[0x20000];
    DWORD count = 0, written = 0, total = 0;
    HANDLE source = CreateFileA(from, 0x80000000, 1, NULL, 3, 0x80, NULL);
    HANDLE target = CreateFileA(to, 0x40000000, 0, NULL, 2, 0x80, NULL);
    while (ReadFile(source, bytes, sizeof bytes, &count, NULL) && count != 0) {
        if (!WriteFile(target, bytes, count, &written, NULL) || written != count) {
            total = 0;
            break;
        }
        total += written;
    }
    CloseHandle(source);
    CloseHandle(target);
    return total;
}

static void save(const char *name, const char *bytes, DWORD count) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, bytes, count, &written, NULL);
    CloseHandle(file);
}

void entry(void) {
    static char self[260], mz[2] = {'M', 'Z'};
    LOADED_IMAGE *image, *second;
    unsigned char *mapped;
    DWORD copied;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetModuleFileNameA(NULL, self, sizeof self);
    copied = copy(self, "ilplug.dll");
    CreateDirectoryA("ildir", NULL);
    copy(self, "ildir\\ildeep.dll");
    copy(self, "ildir\\ilbare");
    copy(self, "il.bin");
    save("ilbad.dll", "hello, not a program", 20);
    save("ilempty.dll", "", 0);
    save("ilmz.dll", mz, 2);

    image = load("ilplug.dll", NULL, copied);
    if (image != NULL) {
        mapped = image->mapped;
        region(" view", mapped);
        line(" same bytes", mapped[0] == 'M' && mapped[1] == 'Z');
        second = load("ilplug.dll", NULL, 0);
        if (second != NULL) {
            line(" same view", second->mapped == mapped);
            line(" same struct", second == image);
        }
        /* 同じ構造体なら、解くのは一度 (32bit は二度目でヒープが壊れる)。 */
        unload(second);
        if (second != image) {
            unload(image);
        }
        region(" view after", mapped);
    }
    copy(self, "ilplug.dll");
    unload(load("ilplug.dll", NULL, 0));
    copy(self, "ilapp.exe");
    held();
    copy(self, "ilplug.dll");
    unload(load("ILPLUG", NULL, 0));
    unload(load("ildeep", "ildir", 0));
    unload(load("ildeep", "nowhere;ildir", 0));
    unload(load("ildeep", "ildir\\", 0));
    unload(load("ildeep", NULL, 0));
    unload(load("ildir\\ildeep", NULL, 0));
    unload(load(".\\ilplug", "nowhere", 0));
    unload(load("ilplug", "ildir", 0));
    unload(load("ilplug", "", 0));
    unload(load("ilbare", "ildir", 0));
    unload(load("ilbare.", "ildir", 0));
    unload(load("il.bin", NULL, 0));
    unload(load("il", NULL, 0));
    unload(load("kernel32", NULL, 0));
    load("ilbad.dll", NULL, 0);
    load("ilempty.dll", NULL, 0);
    load("ilmz.dll", NULL, 0);
    /* 拡張子の無い名前に足すもの。 */
    copy(self, "ilapp.exe");
    copy(self, "ildir\\ildeeper.exe");
    unload(load("ilapp", NULL, 0));
    unload(load("ilapp.", NULL, 0));
    {
        static const WCHAR present[] = {'i', 'l', 'a', 'p', 'p', 0};
        static const WCHAR absent[] = {'i', 'l', 'n', 'o', 'n', 'e', 0};
        search("ilapp", present);
        search("ilnone", absent);
    }
    unload(load("ildeeper", "ildir", 0));
    unload(load("ildeeper.exe", "ildir", 0));
    unload(load("ildeep.dll", "ildir", 0));
    unload(load("ildeep.dll", "nowhere;ildir", 0));
    unload(load("ildeep.dll", "ildir\\", 0));
    unload(load("ildeep.dll", NULL, 0));
    unload(load("ildir\\ildeep.dll", NULL, 0));
    unload(load("kernel32.dll", "ildir", 0));
    DeleteFileA("ilapp.exe");
    DeleteFileA("ildir\\ildeeper.exe");
    SetLastError(0x1234);
    line("unload null", (DWORD)ImageUnload(NULL));
    line(" error", GetLastError());
    load("ilmissing", NULL, 0);
    load("nowhere\\ilplug", NULL, 0);
    load("ildir", NULL, 0);
    load("", NULL, 0);

    DeleteFileA("ilplug.dll");
    DeleteFileA("ildir\\ildeep.dll");
    DeleteFileA("ildir\\ilbare");
    RemoveDirectoryA("ildir");
    DeleteFileA("il.bin");
    DeleteFileA("ilbad.dll");
    DeleteFileA("ilempty.dll");
    DeleteFileA("ilmz.dll");
    put("finished\r\n");
    ExitProcess(42);
}
