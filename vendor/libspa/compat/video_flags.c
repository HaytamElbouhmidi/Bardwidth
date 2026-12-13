/* Bardwidth 0.14.0 | Probe the installed SPA video layout. */
#include <spa/param/video/raw.h>
int main(void) {
    struct spa_video_info_raw info = {0};
    return (int)info.flags;
}
