// ARC の翻訳: 強い参照のインスタンス変数は、dealloc の時に .cxx_destruct が手放す。
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)new;
- (instancetype)init;
@end

int printf(const char *, ...);

@interface Node : NSObject {
@public
    Node *next;
    Node *other;
    int number;
}
+ (Node *)numbered:(int)number;
@end

@implementation Node
+ (Node *)numbered:(int)number {
    Node *node = [Node new];
    node->number = number;
    return node;
}
- (void)dealloc { printf("dealloc %d\n", number); }
@end

int main(void) {
    @autoreleasepool {
        Node *head = [Node numbered:1];
        head->next = [Node numbered:2];
        head->other = [Node numbered:3];
        head->next->next = [Node numbered:4];
        head->other = head->next;
        printf("built %d\n", head->next->next->number);
    }
    printf("done\n");
    return 0;
}
