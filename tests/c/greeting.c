int calls;

const char *greeting(void) {
    ++calls;
#ifdef SECOND
    return "Replacement library";
#else
    return "Hello from C";
#endif
}
