// A class that has no methods yet links, and stops by the name of the first message it does not answer.
__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
+ (instancetype)alloc;
@end
@interface NSFileManager : NSObject
+ (instancetype)defaultManager;
@end
@interface NSToolbar : NSObject
@end

int main(void) {
    [NSToolbar alloc];
    [NSFileManager defaultManager];
    return 0;
}
