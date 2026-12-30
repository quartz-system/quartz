#include <dirent.h>
#include <sys/stat.h>
#include <unistd.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    if (fopen("assets/../private", "r") || fopen("assets/maps/config", "w") ||
        opendir("assets/..") || fopen("/maps/config", "r")) return 1;
    struct stat st;
    if (stat("assets/maps", &st) || !S_ISDIR(st.st_mode) ||
        !access("assets/maps/", W_OK) || !stat("assets/../private", &st)) return 20;
    for (int i = 0; i < 16; i++) {
        DIR *d = opendir("assets");
        if (!d) return 2;
        struct dirent *e = readdir(d);
        if (!e || e->d_type != DT_DIR || strcmp(e->d_name, "maps") ||
            readdir(d) || closedir(d)) return 3;
        d = opendir("assets/maps/");
        if (!d) return 4;
        e = readdir(d);
        if (!e || e->d_type != DT_REG) return 5;
        char path[64];
        if (snprintf(path, sizeof path, "assets/maps/%s", e->d_name) != 18 ||
            closedir(d)) return 6;
        if (stat(path, &st) || !S_ISREG(st.st_mode) || st.st_size != 522) return 21;
        int fd = open(path, O_RDONLY), other = dup(fd);
        char data[5];
        if (fd < 0 || other < 0 || lseek(fd, 510, SEEK_SET) != 510 ||
            read(other, data, 5) != 5 || memcmp(data, "arena", 5) ||
            lseek(fd, 0, SEEK_CUR) != 515 || close(fd) || close(fd) != -1 ||
            read(other, data, 2) != 2 || data[1] != '-' || close(other)) return 22;
        FILE *f = fopen(path, "rb");
        if (!f || fseek(f, -12, SEEK_END) || ftell(f) != 510) return 7;
        int x;
        char word[8];
        if (fscanf(f, "%7s %d", word, &x) != 2 || strcmp(word, "arena") ||
            x != -123 || fgetc(f) != '\n') return 8;
        if (fseek(f, -2, SEEK_CUR) || fgetc(f) != '3') return 9;
        if (fseek(f, -1, SEEK_SET) == 0 || ftell(f) != 520) return 10;
        if (fseek(f, 0, SEEK_END) || fgetc(f) != EOF || !feof(f)) return 11;
        rewind(f);
        if (feof(f) || ftell(f) || fgetc(f) != 'a' || fclose(f)) return 12;
    }
    unsigned hex;
    long val;
    char buf[5];
    if (sscanf("0xff 42", "%x %ld", &hex, &val) != 2 || hex != 255 || val != 42) return 13;
    if (snprintf(buf, sizeof buf, "%06d", -123) != 6 || strcmp(buf, "-001")) return 14;
    if (snprintf(NULL, 0, "%zu", sizeof buf) != 1) return 15;
    FILE *save;
    int writer = open("saves/score", O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (writer >= 0) {
        int alias = dup(writer);
        if (alias < 0 || write(writer,"score ",6) != 6 || close(writer) ||
            write(alias,"42\n1.250ms",10) != 10 || close(alias) ||
            open("saves/score", O_WRONLY | O_APPEND) != -1) return 16;
        return 0;
    }
    save = fopen("assets/maps/score", "r");
    if (save) {
        char line[16];
        double elapsed;
        if (!fgets(line, sizeof line, save) || strcmp(line, "score 42\n") ||
            fscanf(save, "%lf", &elapsed) != 1 || elapsed != 1.25 ||
            fgetc(save) != 'm' || fgetc(save) != 's' || fclose(save)) return 17;
        return printf("%s", line) != 9;
    }
    return printf("%s %04X %ld%%\n", "maps", hex, val) != 14;
}
