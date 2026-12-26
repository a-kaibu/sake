/* ---- ファイルの属性・名前・一覧 (_access・_stat・_findfirst) ----------------------------- */

#define DIRECTORY_ATTRIBUTE 0x10u
#define READONLY_ATTRIBUTE 0x1u
#define NORMAL_ATTRIBUTE 0x80u

/* msvcrt の stat.h の st_mode の値。 */
#define S_IFIFO 0x1000
#define S_IFCHR 0x2000
#define S_IFDIR 0x4000
#define S_IFREG 0x8000
#define S_IREAD 0x0100
#define S_IWRITE 0x0080
#define S_IEXEC 0x0040

#define FILE_TYPE_DISK 1u
#define FILE_TYPE_CHAR 2u
#define FILE_TYPE_PIPE 3u

typedef struct {
    DWORD attributes;
    unsigned long long created;
    unsigned long long accessed;
    unsigned long long written;
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char short_name[14];
} __attribute__((packed, aligned(4))) FindData;

typedef struct {
    DWORD attributes;
    unsigned long long created;
    unsigned long long accessed;
    unsigned long long written;
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} __attribute__((packed, aligned(4))) HandleInformation;

/* msvcrt の struct _finddata_t。 */
typedef struct {
    unsigned int attrib;
    stamp time_create;
    stamp time_access;
    stamp time_write;
    unsigned long size;
    char name[260];
} FindEntry;

/* msvcrt の struct _stat (32 ビットの大きさ) と struct _stati64。 */
typedef struct {
    unsigned int dev;
    unsigned short ino;
    unsigned short mode;
    short nlink;
    short uid;
    short gid;
    unsigned int rdev;
    long size;
    stamp atime;
    stamp mtime;
    stamp ctime;
} Status;

typedef struct {
    unsigned int dev;
    unsigned short ino;
    unsigned short mode;
    short nlink;
    short uid;
    short gid;
    unsigned int rdev;
    long long size;
    stamp atime;
    stamp mtime;
    stamp ctime;
} LongStatus;

IMPORT HANDLE WINAPI FindFirstFileA(const char *pattern, FindData *data);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FindData *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT BOOL WINAPI SetFileAttributesA(const char *name, DWORD attributes);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT DWORD WINAPI GetFullPathNameA(const char *name, DWORD room, char *out, char **part);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD room, char *out);
IMPORT DWORD WINAPI GetDriveTypeA(const char *root);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, HandleInformation *information);
IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);

/* 1970 年 1 月 1 日から年月日までの日数 (1970 年以後)。 */
static long days_from_civil(long year, long month, long day) {
    long shifted = year - (month <= 2 ? 1 : 0);
    long era = shifted / 400;
    long years = shifted - era * 400;
    long in_year = (153 * (month > 2 ? month - 3 : month + 9) + 2) / 5 + day - 1;
    long in_era = years * 365 + years / 4 - years / 100 + in_year;
    return era * 146097 + in_era - 719468;
}

/* ファイルの時刻 (FILETIME、UTC) を、msvcrt と同じく地方時の欄に直してから time_t にする。0 の時刻は missing。
 * 1970 年より前と LAST_YEAR より後は -1。夏時間の規則のある時間帯は localtime と同じく扱わない。 */
static stamp file_seconds(unsigned long long time, stamp missing) {
    unsigned long long local;
    SYSTEMTIME fields;
    TIME_ZONE_INFORMATION zone;
    long long seconds;
    if (time == 0) {
        return missing;
    }
    if (!FileTimeToLocalFileTime(&time, &local) || !FileTimeToSystemTime(&local, &fields)) {
        return -1;
    }
    GetTimeZoneInformation(&zone);
    if (zone.daylight_date.month != 0 && zone.daylight_bias != 0) {
        CrtUnsupported("_stat", "夏時間の規則のある時間帯");
        return -1;
    }
    if (fields.year < 1970 || fields.year > LAST_YEAR) {
        return -1;
    }
    seconds = (long long)days_from_civil(fields.year, fields.month, fields.day) * 86400 + fields.hour * 3600 +
              fields.minute * 60 + fields.second + (zone.bias + zone.standard_bias) * 60;
    return seconds < 0 || seconds > TIME_MAX ? -1 : (stamp)seconds;
}

int _access(const char *name, int mode) {
    DWORD attributes;
    if (name == NULL) {
        invalid_parameter();
        return -1;
    }
    attributes = GetFileAttributesA(name);
    if (attributes == (DWORD)-1) {
        map_os_error(GetLastError());
        return -1;
    }
    if ((attributes & DIRECTORY_ATTRIBUTE) == 0 && (attributes & READONLY_ATTRIBUTE) != 0 && (mode & 2) != 0) {
        thread_data()->os_error = 5;
        set_errno(EACCES);
        return -1;
    }
    return 0;
}

int _chmod(const char *name, int mode) {
    DWORD attributes;
    if (name == NULL) {
        invalid_parameter();
        return -1;
    }
    attributes = GetFileAttributesA(name);
    if (attributes != (DWORD)-1) {
        attributes = (mode & S_IWRITE) != 0 ? attributes & ~READONLY_ATTRIBUTE : attributes | READONLY_ATTRIBUTE;
        if (SetFileAttributesA(name, attributes)) {
            return 0;
        }
    }
    map_os_error(GetLastError());
    return -1;
}

int _unlink(const char *name) {
    return remove(name);
}

int _wunlink(const WCHAR *name) {
    static const WCHAR empty[1] = {0};
    if (!DeleteFileW(name != NULL ? name : empty)) {
        map_os_error(GetLastError());
        return -1;
    }
    return 0;
}

/* 相対の名前を完全な名前にする。out が NULL なら結果の長さで確保する。 */
char *_fullpath(char *out, const char *name, size_t room) {
    char *buffer = out;
    DWORD length;
    if (name == NULL || *name == 0) {
        name = ".";
    }
    if (buffer == NULL) {
        length = GetFullPathNameA(name, 0, NULL, NULL);
        if (length == 0) {
            map_os_error(GetLastError());
            return NULL;
        }
        room = length;
        buffer = (char *)malloc(room);
        if (buffer == NULL) {
            set_errno(ENOMEM);
            return NULL;
        }
    }
    length = GetFullPathNameA(name, (DWORD)room, buffer, NULL);
    if (length == 0 || length >= room) {
        if (length == 0) {
            map_os_error(GetLastError());
        } else {
            set_errno(ERANGE);
        }
        if (out == NULL) {
            free(buffer);
        }
        return NULL;
    }
    return buffer;
}

/* FindFirstFile と FindNextFile の失敗を errno にする。 */
static void find_failure(void) {
    DWORD error = GetLastError();
    set_errno(error == 2 || error == 3 || error == 18 ? ENOENT : error == 8 ? ENOMEM : EINVAL);
}

static void found_entry(const FindData *data, FindEntry *entry) {
    entry->attrib = data->attributes == NORMAL_ATTRIBUTE ? 0 : data->attributes;
    entry->time_create = file_seconds(data->created, -1);
    entry->time_access = file_seconds(data->accessed, -1);
    entry->time_write = file_seconds(data->written, -1);
    entry->size = data->size_low;
    strcpy(entry->name, data->name);
}

intptr_t _findfirst(const char *pattern, FindEntry *entry) {
    FindData data;
    HANDLE find;
    if (entry == NULL || pattern == NULL) {
        invalid_parameter();
        return -1;
    }
    find = FindFirstFileA(pattern, &data);
    if (find == INVALID_HANDLE_VALUE) {
        find_failure();
        return -1;
    }
    found_entry(&data, entry);
    return (intptr_t)find;
}

int _findnext(intptr_t find, FindEntry *entry) {
    FindData data;
    if ((HANDLE)find == INVALID_HANDLE_VALUE || entry == NULL) {
        invalid_parameter();
        return -1;
    }
    if (!FindNextFileA((HANDLE)find, &data)) {
        find_failure();
        return -1;
    }
    found_entry(&data, entry);
    return 0;
}

int _findclose(intptr_t find) {
    if (!FindClose((HANDLE)find)) {
        set_errno(EINVAL);
        return -1;
    }
    return 0;
}

static int has_extension(const char *name, const char *extension) {
    size_t length = strlen(name);
    size_t i;
    if (length < 4) {
        return 0;
    }
    for (i = 0; i < 4; i++) {
        if (tolower((unsigned char)name[length - 4 + i]) != extension[i]) {
            return 0;
        }
    }
    return 1;
}

/* 属性と名前から st_mode を作る (持ち主の許可を group と others にも写す)。 */
static unsigned short mode_of(DWORD attributes, const char *name) {
    const char *rest = name[0] != 0 && name[1] == ':' ? name + 2 : name;
    int root = (rest[0] == '\\' || rest[0] == '/') && rest[1] == 0;
    unsigned int mode = root || (attributes & DIRECTORY_ATTRIBUTE) != 0 || rest[0] == 0 ? S_IFDIR | S_IEXEC : S_IFREG;
    mode |= (attributes & READONLY_ATTRIBUTE) != 0 ? S_IREAD : S_IREAD | S_IWRITE;
    if (has_extension(name, ".exe") || has_extension(name, ".cmd") || has_extension(name, ".bat") || has_extension(name, ".com")) {
        mode |= S_IEXEC;
    }
    return (unsigned short)(mode | (mode & 0700) >> 3 | (mode & 0700) >> 6);
}

/* 名前のドライブの番号 (A が 0)。名前にドライブが無ければ現在のディレクトリのもの。 */
static unsigned int drive_of(const char *name) {
    char current[261];
    if (name[0] != 0 && name[1] == ':') {
        return (unsigned int)(tolower((unsigned char)name[0]) - 'a');
    }
    if (GetCurrentDirectoryA(sizeof(current), current) == 0 || current[1] != ':') {
        return (unsigned int)-1;
    }
    return (unsigned int)(tolower((unsigned char)current[0]) - 'a');
}

static int stat_long(const char *name, LongStatus *status) {
    FindData data;
    HANDLE find;
    if (name == NULL || status == NULL) {
        invalid_parameter();
        return -1;
    }
    memset(status, 0, sizeof(*status));
    if (strchr(name, '?') != NULL || strchr(name, '*') != NULL || (name[0] != 0 && name[1] == ':' && name[2] == 0)) {
        thread_data()->os_error = 2;
        set_errno(ENOENT);
        return -1;
    }
    find = FindFirstFileA(name, &data);
    if (find == INVALID_HANDLE_VALUE) {
        /* 根のディレクトリは FindFirstFile で見つからないので、在るドライブの根かを確かめる。 */
        char full[261];
        DWORD length = GetFullPathNameA(name, sizeof(full), full, NULL);
        if ((strchr(name, '.') == NULL && strchr(name, '\\') == NULL && strchr(name, '/') == NULL) || length != 3 ||
            GetDriveTypeA(full) <= 1) {
            thread_data()->os_error = 2;
            set_errno(ENOENT);
            return -1;
        }
        memset(&data, 0, sizeof(data));
        data.attributes = DIRECTORY_ATTRIBUTE;
        /* 根のディレクトリの時刻は 1980 年 1 月 1 日 0 時 (地方時)。 */
        status->mtime = file_seconds(119600064000000000ull, 0);
        status->atime = status->mtime;
        status->ctime = status->mtime;
    } else {
        FindClose(find);
        status->mtime = file_seconds(data.written, 0);
        status->atime = file_seconds(data.accessed, status->mtime);
        status->ctime = file_seconds(data.created, status->mtime);
    }
    status->mode = mode_of(data.attributes, name);
    status->nlink = 1;
    status->size = (long long)(((unsigned long long)data.size_high << 32) | data.size_low);
    status->dev = drive_of(name);
    status->rdev = status->dev;
    return 0;
}

int _stati64(const char *name, LongStatus *status) {
    return stat_long(name, status);
}

int _stat(const char *name, Status *status) {
    LongStatus long_status;
    if (status == NULL) {
        invalid_parameter();
        return -1;
    }
    if (stat_long(name, &long_status) != 0) {
        return -1;
    }
    if (long_status.size > 0x7FFFFFFF) {
        set_errno(EINVAL);
        return -1;
    }
    memset(status, 0, sizeof(*status));
    status->dev = long_status.dev;
    status->mode = long_status.mode;
    status->nlink = long_status.nlink;
    status->rdev = long_status.rdev;
    status->size = (long)long_status.size;
    status->atime = long_status.atime;
    status->mtime = long_status.mtime;
    status->ctime = long_status.ctime;
    return 0;
}

int _fstat(int fd, Status *status) {
    HandleInformation information;
    HANDLE handle;
    DWORD type;
    DWORD available = 0;
    unsigned int mode;
    if (status == NULL) {
        invalid_parameter();
        return -1;
    }
    if (!fd_valid(fd)) {
        thread_data()->os_error = 0;
        set_errno(EBADF);
        return -1;
    }
    memset(status, 0, sizeof(*status));
    handle = fds[fd].handle;
    type = GetFileType(handle) & ~0x8000u;
    if (type == FILE_TYPE_CHAR || type == FILE_TYPE_PIPE) {
        mode = type == FILE_TYPE_CHAR ? S_IFCHR : S_IFIFO;
        status->dev = (unsigned int)fd;
        status->rdev = (unsigned int)fd;
        status->nlink = 1;
        if (type == FILE_TYPE_PIPE && PeekNamedPipe(handle, NULL, 0, NULL, &available, NULL)) {
            status->size = (long)available;
        }
        status->mode = (unsigned short)mode;
        return 0;
    }
    if (type != FILE_TYPE_DISK) {
        map_os_error(GetLastError());
        set_errno(EBADF);
        return -1;
    }
    if (!GetFileInformationByHandle(handle, &information)) {
        map_os_error(GetLastError());
        return -1;
    }
    if (information.size_high != 0 || information.size_low > 0x7FFFFFFF) {
        set_errno(EINVAL);
        return -1;
    }
    mode = S_IFREG | ((information.attributes & READONLY_ATTRIBUTE) != 0 ? S_IREAD : S_IREAD | S_IWRITE);
    status->mode = (unsigned short)(mode | (mode & 0700) >> 3 | (mode & 0700) >> 6);
    status->nlink = (short)information.links;
    status->size = (long)information.size_low;
    status->mtime = file_seconds(information.written, 0);
    status->atime = file_seconds(information.accessed, status->mtime);
    status->ctime = file_seconds(information.created, status->mtime);
    return 0;
}
