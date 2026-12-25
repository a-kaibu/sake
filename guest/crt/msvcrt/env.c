#include "internal.h"

/* ---- 環境変数 (getenv・_putenv の仲間) ------------------------------------------------------- */

/*
 * バイトの環境の表 (_environ) は起動で作る。16 ビットの単位の表 (wide_environ) は、初めて要るときに OS の環境から作る
 * (guest/crtenv.golden と、起動の後に変えた変数が見えることを測った)。どちらの _putenv も、ある表の両方と OS の環境を変える。
 */

IMPORT BOOL WINAPI SetEnvironmentVariableA(const char *name, const char *value);
IMPORT BOOL WINAPI SetEnvironmentVariableW(const WCHAR *name, const WCHAR *value);
IMPORT int WINAPI MultiByteToWideChar(DWORD code_page, DWORD flags, const char *text, int length, WCHAR *to, int room);
IMPORT int WINAPI WideCharToMultiByte(DWORD code_page, DWORD flags, const WCHAR *text, int length, char *to, int room, const char *fallback, BOOL *used);

#define ANSI_PAGE 0

#include "bytes.h"
#define TABLE _environ
#define INITIAL __initenv
#define FOLD(c) tolower((unsigned char)(c))
#define INITIALLY initial_byte
#define PLACE_OF byte_place
#define VALUE_OF byte_value
#define COPY byte_copy
#define STORE store_bytes
#define VALUE_INTO bytes_into
#define CHECKED_ROOM byte_room
#define PAIRED byte_pair
#include "env.h"
#undef TABLE
#undef INITIAL
#undef FOLD
#undef INITIALLY
#undef PLACE_OF
#undef VALUE_OF
#undef COPY
#undef STORE
#undef VALUE_INTO
#undef CHECKED_ROOM
#undef PAIRED
#include "unnamed.h"

#include "units.h"
#define TABLE wide_environ
#define INITIAL __winitenv
#define FOLD(c) ((c) < 0x80 ? tolower((int)(c)) : (int)(c))
#define INITIALLY initial_unit
#define PLACE_OF unit_place
#define VALUE_OF unit_value
#define COPY unit_copy
#define STORE store_units
#define VALUE_INTO units_into
#define CHECKED_ROOM unit_room
#define PAIRED unit_pair
#include "env.h"
#undef TABLE
#undef INITIAL
#undef FOLD
#undef INITIALLY
#undef PLACE_OF
#undef VALUE_OF
#undef COPY
#undef STORE
#undef VALUE_INTO
#undef CHECKED_ROOM
#undef PAIRED
#include "unnamed.h"

/* 環境の錠 (ENV_LOCK) を取って探す。 */
char *getenv(const char *name) {
    char *value;
    if (name == NULL) {
        invalid_parameter();
        return NULL;
    }
    lock_number(ENV_LOCK);
    value = byte_value(_environ, name);
    unlock_number(ENV_LOCK);
    return value;
}

/* 16 ビットの単位の表。無ければ OS の環境から作る。作れなければ NULL。呼び手が錠を持つ。 */
static WCHAR **wide_table(void) {
    return wide_environ != NULL || build_wide_environ() ? wide_environ : NULL;
}

WCHAR *_wgetenv(const WCHAR *name) {
    WCHAR *value;
    if (name == NULL) {
        invalid_parameter();
        return NULL;
    }
    lock_number(ENV_LOCK);
    value = unit_value(wide_table(), name);
    unlock_number(ENV_LOCK);
    return value;
}

int getenv_s(size_t *length, char *to, size_t size, const char *name) {
    int answer;
    if (!byte_room(length, to, size)) {
        return EINVAL;
    }
    lock_number(ENV_LOCK);
    answer = bytes_into(length, to, size, name, _environ);
    unlock_number(ENV_LOCK);
    return answer;
}

int _wgetenv_s(size_t *length, WCHAR *to, size_t size, const WCHAR *name) {
    int answer;
    if (!unit_room(length, to, size)) {
        return EINVAL;
    }
    lock_number(ENV_LOCK);
    answer = units_into(length, to, size, name, name == NULL ? NULL : wide_table());
    unlock_number(ENV_LOCK);
    return answer;
}

/* 「名前=値」の形か (名前は空でなく、= で始まらない)。 */
static int has_name(const void *eq, const void *start) {
    if (eq == NULL || eq == start) {
        set_errno(EINVAL);
        return 0;
    }
    return 1;
}

/* text の ANSI の写し。取れなければ NULL。 */
static char *narrowed(const WCHAR *text) {
    int room = WideCharToMultiByte(ANSI_PAGE, 0, text, -1, NULL, 0, NULL, NULL);
    char *to = (char *)allocate((size_t)room);
    if (to != NULL) {
        WideCharToMultiByte(ANSI_PAGE, 0, text, -1, to, room, NULL, NULL);
    }
    return to;
}

/* text の 16 ビットの単位の写し。取れなければ NULL。 */
static WCHAR *widened(const char *text) {
    int room = MultiByteToWideChar(ANSI_PAGE, 0, text, -1, NULL, 0);
    WCHAR *to = (WCHAR *)allocate((size_t)room * sizeof(WCHAR));
    if (to != NULL) {
        MultiByteToWideChar(ANSI_PAGE, 0, text, -1, to, room);
    }
    return to;
}

/* 表を変え、OS の環境を変える。0 か errno の値。呼び手が錠を持つ。 */
static int change_bytes(char *entry) {
    char *eq = strchr(entry, '=');
    WCHAR *wide = NULL;
    int stored = store_bytes(&_environ, entry);
    if (stored && wide_environ != NULL) {
        wide = widened(entry);
        stored = wide != NULL && store_units(&wide_environ, wide);
        free(wide);
    }
    if (!stored) {
        set_errno(ENOMEM);
        return ENOMEM;
    }
    *eq = 0;
    if (!SetEnvironmentVariableA(entry, eq[1] == 0 ? NULL : eq + 1)) {
        set_errno(EILSEQ);
        return EILSEQ;
    }
    return 0;
}

static int change_units(WCHAR *entry) {
    WCHAR *eq = wcschr(entry, '=');
    char *narrow;
    int stored = wide_table() != NULL && store_units(&wide_environ, entry);
    if (stored) {
        narrow = narrowed(entry);
        stored = narrow != NULL && store_bytes(&_environ, narrow);
        free(narrow);
    }
    if (!stored) {
        set_errno(ENOMEM);
        return ENOMEM;
    }
    *eq = 0;
    if (!SetEnvironmentVariableW(entry, eq[1] == 0 ? NULL : eq + 1)) {
        set_errno(EILSEQ);
        return EILSEQ;
    }
    return 0;
}

/* 写し entry (取れなければ NULL) で環境を変えて返す。 */
static int apply_bytes(char *entry) {
    int answer;
    if (entry == NULL) {
        set_errno(ENOMEM);
        return ENOMEM;
    }
    if (!has_name(strchr(entry, '='), entry)) {
        free(entry);
        return EINVAL;
    }
    lock_number(ENV_LOCK);
    answer = change_bytes(entry);
    unlock_number(ENV_LOCK);
    free(entry);
    return answer;
}

static int apply_units(WCHAR *entry) {
    int answer;
    if (entry == NULL) {
        set_errno(ENOMEM);
        return ENOMEM;
    }
    if (!has_name(wcschr(entry, '='), entry)) {
        free(entry);
        return EINVAL;
    }
    lock_number(ENV_LOCK);
    answer = change_units(entry);
    unlock_number(ENV_LOCK);
    free(entry);
    return answer;
}

int _putenv(const char *text) {
    if (text == NULL) {
        invalid_parameter();
        return -1;
    }
    return apply_bytes(byte_copy(text)) == 0 ? 0 : -1;
}

int _wputenv(const WCHAR *text) {
    if (text == NULL) {
        invalid_parameter();
        return -1;
    }
    return apply_units(unit_copy(text)) == 0 ? 0 : -1;
}

int _putenv_s(const char *name, const char *value) {
    if (name == NULL || value == NULL) {
        invalid_parameter();
        return EINVAL;
    }
    return apply_bytes(byte_pair(name, value));
}

int _wputenv_s(const WCHAR *name, const WCHAR *value) {
    if (name == NULL || value == NULL) {
        invalid_parameter();
        return EINVAL;
    }
    return apply_units(unit_pair(name, value));
}
