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

/* v2.0.0 — 2단계(비전) 판독 · 모델 내려받기 */
uint8_t *dg_analyze_vision(const uint8_t *rgba, int32_t w, int32_t h,
                           const char *learn_path, const char *edits,
                           const char *vision_json, int32_t *out_len);
uint8_t *dg_vision_prompt(int32_t w, int32_t h, int32_t *out_len);
uint8_t *dg_model_plan(const char *dir, int32_t *out_len);
uint8_t *dg_model_state(const char *dir, int32_t *out_len);
uint8_t *dg_model_verify(const char *dir, const char *name, int32_t *out_len);

void dg_free(uint8_t *ptr, int32_t len);

#ifdef __cplusplus
}
#endif

#endif
