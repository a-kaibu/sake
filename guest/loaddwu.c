/* guest/loaddx43u.c を、dwrite.dll を先に読み込んで行うゲスト。 */
#define LOAD_NAME "loaddwu"
#define LOAD_FIRST "dwrite.dll"
#define LOAD_FIRST_ENTRY "DWriteCreateFactory"
#define LOAD_SECOND "winmm.dll"
#define LOAD_WITH_USER
#include "loaddx43.c"
