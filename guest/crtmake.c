/* msvcrt.dll の _makepath・_makepath_s。行の形は pathparts.h。 */
#define NAME "crtmake"
#define UNIT char
#define SPLIT _splitpath
#define SPLIT_S _splitpath_s
#define MAKE _makepath
#define MAKE_S _makepath_s
#define MAKES
#include "pathparts.h"
