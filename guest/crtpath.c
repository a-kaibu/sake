/* msvcrt.dll の _splitpath・_splitpath_s。行の形は pathparts.h。 */
#define NAME "crtpath"
#define UNIT char
#define SPLIT _splitpath
#define SPLIT_S _splitpath_s
#define MAKE _makepath
#define MAKE_S _makepath_s
#include "pathparts.h"
