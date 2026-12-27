/*
 * imagehlp の ImageLoad・ImageUnload (sake の kernelbase.dll)。Windows の imagehlp と同じく、ユーザーモードで
 * kernel32 の関数だけを使って作る (guest/imageload.golden・x64imageload.golden で測った)。
 *
 * - 読み込んだ像は一覧に持つ。名前が一覧の ModuleName と (ASCII の大小を区別せず) 同じなら、同じ構造体を返して
 *   最後のエラーを変えない。
 * - ファイルは名前のとおりに開き、開けなければ DllPath を SearchPath で探す (拡張子の無い名前には .exe を足す)。
 *   ModuleName は、開いた名前 (探したときは見つけた道筋全部)。
 */
typedef unsigned int DWORD;
typedef int BOOL;
typedef long LONG;
typedef void *HANDLE;
typedef unsigned short WORD;
typedef __SIZE_TYPE__ SIZE_T;

#define WINAPI __stdcall
#define IMPORT __declspec(dllimport)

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

/* kernelbase.c の CRITICAL_SECTION と同じ形。 */
typedef struct {
    SIZE_T debug_info;
    volatile LONG lock_count;
    DWORD recursion_count;
    SIZE_T owning_thread;
    SIZE_T lock_semaphore;
    SIZE_T spin_count;
} SECTION;

void WINAPI EnterCriticalSection(SECTION *section);
void WINAPI LeaveCriticalSection(SECTION *section);
void WINAPI SetLastError(DWORD code);
DWORD WINAPI GetLastError(void);
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition,
                                 DWORD flags, HANDLE template_file);
IMPORT DWORD WINAPI SearchPathA(const char *places, const char *name, const char *extension, DWORD room, char *buffer,
                                char **part);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);
IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low,
                                        const unsigned short *name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *view);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *memory);

#define INVALID_FILE ((HANDLE)-1)
#define GENERIC_READ 0x80000000u
#define SHARE_ALL 7u
#define OPEN_EXISTING 3u
#define PAGE_READONLY 2u
#define FILE_MAP_READ 4u
#define ERROR_FILE_NOT_FOUND 2u
#define ERROR_NOT_ENOUGH_MEMORY 8u
#define ERROR_BAD_FORMAT 11u
#define ERROR_INVALID_PARAMETER 87u
#define PATH_ROOM 260

static SECTION image_lock = {0, -1, 0, 0, 0, 0};
static LINKS images = {&images, &images};

static LOADED_IMAGE *owner(LINKS *links) {
    return (LOADED_IMAGE *)((unsigned char *)links - __builtin_offsetof(LOADED_IMAGE, links));
}

static int same_name(const char *a, const char *b) {
    for (;; a++, b++) {
        char x = *a >= 'A' && *a <= 'Z' ? (char)(*a + 32) : *a;
        char y = *b >= 'A' && *b <= 'Z' ? (char)(*b + 32) : *b;
        if (x != y) {
            return 0;
        }
        if (x == 0) {
            return 1;
        }
    }
}

static HANDLE open_image(const char *name) {
    return CreateFileA(name, GENERIC_READ, SHARE_ALL, 0, OPEN_EXISTING, 0x80, 0);
}

static WORD word_at(const unsigned char *at) {
    return (WORD)(at[0] | (at[1] << 8));
}

static DWORD dword_at(const unsigned char *at) {
    return (DWORD)word_at(at) | ((DWORD)word_at(at + 2) << 16);
}

/* PE の見出し。MZ と PE の印が無いか、見出しがファイルに収まらなければ NULL。 */
static unsigned char *nt_headers(unsigned char *base, DWORD size) {
    DWORD offset;
    if (size < 64 || word_at(base) != 0x5A4D) {
        return 0;
    }
    offset = dword_at(base + 0x3C);
    if (offset > size || size - offset < 24 || dword_at(base + offset) != 0x4550) {
        return 0;
    }
    return base + offset;
}

/* 開いたファイル `file` を写して `image` の欄を埋める。失敗すれば最後のエラーを置いて 0。 */
static int map_image(LOADED_IMAGE *image, HANDLE file) {
    DWORD size = GetFileSize(file, 0);
    HANDLE mapping = CreateFileMappingW(file, 0, PAGE_READONLY, 0, 0, 0);
    unsigned char *base, *headers;
    if (mapping == 0) {
        return 0;
    }
    base = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
    CloseHandle(mapping);
    if (base == 0) {
        return 0;
    }
    headers = nt_headers(base, size);
    if (headers == 0) {
        UnmapViewOfFile(base);
        SetLastError(ERROR_BAD_FORMAT);
        return 0;
    }
    image->file = file;
    image->mapped = base;
    image->headers = headers;
    image->sections = headers + 24 + word_at(headers + 20);
    image->last_section = image->sections;
    image->section_count = word_at(headers + 6);
    image->characteristics = word_at(headers + 22);
    image->read_only = 1;
    image->version = 1;
    image->size_of_image = size;
    return 1;
}

static LOADED_IMAGE *load_new(const char *name, const char *places) {
    char found[PATH_ROOM];
    LOADED_IMAGE *image;
    HANDLE heap = GetProcessHeap();
    HANDLE file = open_image(name);
    DWORD length = 0, i;
    if (file == INVALID_FILE) {
        DWORD written = SearchPathA(places, name, ".exe", PATH_ROOM, found, 0);
        if (written == 0) {
            return 0;
        }
        if (written >= PATH_ROOM) {
            CrtUnsupported("ImageLoad", "MAX_PATH 以上の道筋");
            return 0;
        }
        name = found;
        file = open_image(name);
        if (file == INVALID_FILE) {
            /* 探せたのに開けないのは、sake が中身を持たないシステムの DLL だけ。 */
            if (GetLastError() == ERROR_FILE_NOT_FOUND) {
                CrtUnsupported("ImageLoad", "中身の無いシステムの DLL");
            }
            return 0;
        }
    }
    while (name[length] != 0) {
        length++;
    }
    image = HeapAlloc(heap, 8, sizeof *image + length + 1);
    if (image == 0) {
        CloseHandle(file);
        SetLastError(ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    image->module_name = (char *)(image + 1);
    for (i = 0; i <= length; i++) {
        image->module_name[i] = name[i];
    }
    if (!map_image(image, file)) {
        DWORD error = GetLastError();
        HeapFree(heap, 0, image);
        CloseHandle(file);
        SetLastError(error);
        return 0;
    }
    image->links.next = &images;
    image->links.previous = images.previous;
    images.previous->next = &image->links;
    images.previous = &image->links;
    SetLastError(0);
    return image;
}

LOADED_IMAGE *WINAPI ImageLoad(const char *name, const char *places) {
    LOADED_IMAGE *image = 0;
    LINKS *at;
    if (name == 0) {
        CrtUnsupported("ImageLoad", "NULL の名前");
        return 0;
    }
    if (name[0] == 0) {
        SetLastError(ERROR_INVALID_PARAMETER);
        return 0;
    }
    EnterCriticalSection(&image_lock);
    for (at = images.next; at != &images; at = at->next) {
        if (same_name(name, owner(at)->module_name)) {
            image = owner(at);
            break;
        }
    }
    if (image == 0) {
        image = load_new(name, places);
    }
    LeaveCriticalSection(&image_lock);
    return image;
}

BOOL WINAPI ImageUnload(LOADED_IMAGE *image) {
    DWORD error = GetLastError();
    LINKS *at;
    EnterCriticalSection(&image_lock);
    for (at = images.next; at != &images; at = at->next) {
        if (owner(at) == image) {
            at->previous->next = at->next;
            at->next->previous = at->previous;
            UnmapViewOfFile(image->mapped);
            CloseHandle(image->file);
            HeapFree(GetProcessHeap(), 0, image);
            LeaveCriticalSection(&image_lock);
            SetLastError(error);
            return 1;
        }
    }
    LeaveCriticalSection(&image_lock);
    SetLastError(ERROR_INVALID_PARAMETER);
    return 0;
}
