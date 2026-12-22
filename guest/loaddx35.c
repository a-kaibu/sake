/* guest/loaddx43.c を、35 版を先に読み込んで行うゲスト。 */
#define LOAD_NAME "loaddx35"
#define LOAD_FIRST "d3dx9_35.dll"
#define LOAD_FIRST_ENTRY "D3DXAssembleShader"
#define LOAD_SECOND "d3dx9_43.dll"
#include "loaddx43.c"
