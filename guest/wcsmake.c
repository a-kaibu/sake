/* msvcrt.dll の _wmakepath・_wmakepath_s。行の形は pathparts.h。 */
#define NAME "wcsmake"
#define UNIT unsigned short
#define SPLIT _wsplitpath
#define SPLIT_S _wsplitpath_s
#define MAKE _wmakepath
#define MAKE_S _wmakepath_s
#define MAKES
#include "pathparts.h"
