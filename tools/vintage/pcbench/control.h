/* Included inside 86Box 6.0's pc_run, after endblit. The guest has no
   access to the pipe. Stopping between slices leaves guest time frozen. */
{
    static FILE *out;
    static unsigned remaining = 1;
    static uint64_t ticks;
    if (!out) {
        const char *fd = getenv("DOS_BENCH_FD");
        if (!fd || !(out = fdopen(atoi(fd), "wb")) || force_10ms)
            _Exit(2);
    }
    ticks++;
    if (!--remaining) {
        fprintf(out, "%" PRIu64 " %s %d %u\n", ticks, cpu_f->internal_name, cpu_s->rspeed, mem_size);
        fflush(out);
        unsigned a, b, w, h;
        char line[128];
        for (;;) {
            if (!fgets(line, sizeof line, stdin)) _Exit(0);
            if (sscanf(line, "run %u", &a) == 1 && a && a <= 120000) {
                remaining = a;
                break;
            }
            if (!strcmp(line, "comet\n")) {
                fprintf(out, "%llu %llu %llu %llu\n", comet_begin, comet_end, comet_first, comet_second);
            } else if (sscanf(line, "key %u %u", &a, &b) == 2 && a < 2 && b < 512) {
                keyboard_input(a, b);
            } else if (sscanf(line, "board %u %u %u %u", &a, &b, &w, &h) == 4
                       && a < 800 && b < 600 && w && h && w <= 800-a && h <= 600-b) {
                bitmap_t *display = monitors[0].target_buffer;
                if (!display || display->w < 800 || display->h < 600) _Exit(3);
                /* Twelve samples across each square, away from grid lines. */
                uint32_t samples[96][96];
                for (unsigned y = 0; y < 96; y++) {
                    unsigned row = b + (y / 12 * 16 + y % 12 + 2) * h / 128;
                    for (unsigned x = 0; x < 96; x++) {
                        unsigned col = a + (x / 12 * 16 + x % 12 + 2) * w / 128;
                        samples[y][x] = display->line[row][col] & 0xffffff;
                    }
                }
                fwrite(samples, sizeof samples, 1, out);
            } else if (!strcmp(line, "video\n")) {
                bitmap_t *display = monitors[0].target_buffer;
                if (!display || display->w < 800 || display->h < 600) _Exit(3);
                for (int line_no = 0; line_no < 600; line_no++)
                    fwrite(display->line[line_no], sizeof(uint32_t), 800, out);
            } else {
                _Exit(4);
            }
            fflush(out);
        }
    }
}
