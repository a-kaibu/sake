// A system class this runtime does not register exists on a real Mac, so asking for it must stop instead of answering nil.
typedef struct objc_class *Class;
id objc_getClass(const char *name);

__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end

int main(void) {
    return objc_getClass("NSFileManager") != 0;
}
