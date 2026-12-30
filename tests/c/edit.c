#include <sys/stat.h>
#include <dirent.h>
#include <stdio.h>
int main(void) {
    if (!remove("assets/maps/config") || !remove("saves/../private") ||
        !rename("saves/config","assets/moved")) return 1;
    FILE *f=fopen("saves/moved","r");
    if (f) {
        if (fgetc(f)!='a'||fclose(f)||remove("saves/moved")) return 2;
        return puts("removed")<0;
    }
    f=fopen("saves/config","r");
    if (!f) {
        DIR *dir = opendir("saves/new");
        if (dir) return closedir(dir) || puts("created")<0;
        if (!mkdir("assets/new",0700) || !mkdir("saves/../private",0700) || mkdir("saves/new",0700)) return 4;
        return puts("gone")<0;
    }
    if (setvbuf(f,NULL,_IONBF,0)||fflush(f)||fclose(f)||rename("saves/config","saves/moved")) return 3;
    return puts("moved")<0;
}
