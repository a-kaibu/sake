#include "internal.h"

/* ---- 使っていないファイルの名前 (tmpnam・_wtmpnam) --------------------------------------------- */

/* 名前の番号の数 (msvcrt の TMP_MAX)。番号は 0 からこの手前まで。 */
#define TEMP_NAMES 32767u
#define TEMP_ATTRIBUTES_NONE 0xFFFFFFFFu

IMPORT DWORD WINAPI GetFileAttributesA(const char *name);

/* 次に使う番号。narrow と wide は別に数える。 */
static unsigned int narrow_next;
static unsigned int wide_next;

/* value を 32 進 (小文字) で書き、次の位置を返す。 */
static char *put_base32(char *to, DWORD value) {
    char digits[8];
    int count = 0;
    do {
        DWORD digit = value & 31u;
        digits[count++] = (char)(digit < 10 ? '0' + digit : 'a' + (digit - 10));
        value >>= 5;
    } while (value != 0);
    while (count > 0) {
        *to++ = digits[--count];
    }
    return to;
}

/* 番号 number の名前 `\s<プロセスの番号>.<番号>`。番号は 32 進で、0 は何も書かない。 */
static void temp_name_of(char name[TEMP_NAME_ROOM], DWORD process, unsigned int number) {
    char *at = name;
    *at++ = '\\';
    *at++ = 's';
    at = put_base32(at, process);
    *at++ = '.';
    if (number != 0) {
        at = put_base32(at, number);
    }
    *at = 0;
}

/* 同じ名前のファイルやフォルダーの無い次の名前を作る。番号を使い切っていれば 0。 */
static int free_name(char name[TEMP_NAME_ROOM], unsigned int *next) {
    DWORD process = GetCurrentProcessId();
    int made = 0;
    lock_number(TMPNAM_LOCK);
    while (!made && *next < TEMP_NAMES) {
        temp_name_of(name, process, (*next)++);
        made = GetFileAttributesA(name) == TEMP_ATTRIBUTES_NONE;
    }
    unlock_number(TMPNAM_LOCK);
    return made;
}

/* 使い切った後は、何も書かずに to を返す (NULL なら NULL)。 */
char *tmpnam(char *to) {
    char name[TEMP_NAME_ROOM];
    char *own = to != NULL ? to : thread_data()->temp_name;
    if (!free_name(name, &narrow_next)) {
        return to;
    }
    memcpy(own, name, strlen(name) + 1);
    return own;
}

WCHAR *_wtmpnam(WCHAR *to) {
    char name[TEMP_NAME_ROOM];
    WCHAR *own = to != NULL ? to : thread_data()->temp_units;
    size_t at = 0;
    if (!free_name(name, &wide_next)) {
        return to;
    }
    do {
        own[at] = (unsigned char)name[at];
    } while (name[at++] != 0);
    return own;
}
