#include <stdio.h>
extern const char *greeting(void);
extern int calls;

int main(void) {
    if (calls != 0 || puts(greeting()) < 0)
        return 1;
    return calls != 1;
}
