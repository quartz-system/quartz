#pragma once
#define IFF_UP 1
unsigned if_nametoindex(const char *);
#define IF_NAMESIZE 16
char *if_indextoname(unsigned, char *);
