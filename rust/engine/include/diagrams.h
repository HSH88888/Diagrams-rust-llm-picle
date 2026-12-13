#ifndef DIAGRAMS_H
#define DIAGRAMS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

int32_t dg_version(void);
int32_t dg_selftest(void);

/* Each returns a heap buffer of `*out_len` bytes; free with dg_free(). */
uint8_t *dg_analyze(const uint8_t *rgba, int32_t w, int32_t h,
                    const char *learn_path, const char *edits, int32_t *out_len);
uint8_t *dg_cutout(const uint8_t *rgba, int32_t w, int32_t h, int32_t *out_len);
uint8_t *dg_redraw_png(const uint8_t *rgba, int32_t w, int32_t h,
                       const char *learn_path, const char *edits, int32_t *out_len);
uint8_t *dg_redraw_svg(const uint8_t *rgba, int32_t w, int32_t h,
                       const char *learn_path, const char *edits, int32_t *out_len);
uint8_t *dg_sample(int32_t idx, int32_t *out_len);
int32_t dg_learn(const char *path, const char *line);

void dg_free(uint8_t *ptr, int32_t len);

#ifdef __cplusplus
}
#endif

#endif
