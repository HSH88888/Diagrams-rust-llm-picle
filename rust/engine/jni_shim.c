/* Java(com.hsh.diagrambrain.NativeBrain) ↔ Rust(diagrams_engine) 다리.
 *
 * 바이트는 그대로 넘긴다 — 화면 Bitmap 의 RGBA 버퍼, PNG/SVG 출력, UTF-8 JSON.
 * JNI 헤더는 NDK/JDK 의 jni.h 만 쓴다(외부 라이브러리 없음).
 */
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "diagrams.h"

static uint8_t *copy_bytes(JNIEnv *env, jbyteArray arr, jint *len) {
    *len = (*env)->GetArrayLength(env, arr);
    uint8_t *buf = (uint8_t *) malloc((size_t) (*len > 0 ? *len : 1));
    if (buf == NULL) return NULL;
    (*env)->GetByteArrayRegion(env, arr, 0, *len, (jbyte *) buf);
    return buf;
}

static jstring utf8_string(JNIEnv *env, uint8_t *data, int32_t len) {
    if (data == NULL) return (*env)->NewStringUTF(env, "");
    /* JSON/SVG are UTF-8; NewStringUTF expects modified UTF-8, which is
       identical for all bytes BMP characters use here except NUL — we
       decode to UTF-16 properly instead so Korean never breaks. */
    jstring out;
    if (len == 0) {
        out = (*env)->NewStringUTF(env, "");
    } else {
        /* count code points, build UTF-16 */
        jchar *u16 = (jchar *) malloc(sizeof(jchar) * (size_t) len);
        int32_t n = 0;
        int32_t i = 0;
        while (i < len) {
            uint32_t cp;
            unsigned char c = data[i];
            if (c < 0x80) { cp = c; i += 1; }
            else if ((c >> 5) == 0x6 && i + 1 < len) { cp = ((c & 0x1F) << 6) | (data[i + 1] & 0x3F); i += 2; }
            else if ((c >> 4) == 0xE && i + 2 < len) { cp = ((c & 0x0F) << 12) | ((data[i + 1] & 0x3F) << 6) | (data[i + 2] & 0x3F); i += 3; }
            else if ((c >> 3) == 0x1E && i + 3 < len) { cp = ((c & 0x07) << 18) | ((data[i + 1] & 0x3F) << 12) | ((data[i + 2] & 0x3F) << 6) | (data[i + 3] & 0x3F); i += 4; }
            else { cp = 0xFFFD; i += 1; }
            if (cp >= 0x10000) {
                cp -= 0x10000;
                u16[n++] = (jchar) (0xD800 + (cp >> 10));
                u16[n++] = (jchar) (0xDC00 + (cp & 0x3FF));
            } else {
                u16[n++] = (jchar) cp;
            }
        }
        out = (*env)->NewString(env, u16, n);
        free(u16);
    }
    dg_free(data, len);
    return out;
}

static jbyteArray byte_array(JNIEnv *env, uint8_t *data, int32_t len) {
    if (data == NULL) data = (uint8_t *) calloc(1, 1);
    jbyteArray out = (*env)->NewByteArray(env, len);
    if (len > 0) (*env)->SetByteArrayRegion(env, out, 0, len, (jbyte *) data);
    dg_free(data, len);
    return out;
}

JNIEXPORT jint JNICALL
Java_com_hsh_diagrambrain_NativeBrain_version(JNIEnv *env, jclass cls) {
    (void) env; (void) cls;
    return (jint) dg_version();
}

JNIEXPORT jint JNICALL
Java_com_hsh_diagrambrain_NativeBrain_selftest(JNIEnv *env, jclass cls) {
    (void) env; (void) cls;
    return (jint) dg_selftest();
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_analyze(JNIEnv *env, jclass cls, jbyteArray rgba,
                                              jint w, jint h, jstring learn, jstring edits) {
    (void) cls;
    jint len = 0;
    uint8_t *buf = copy_bytes(env, rgba, &len);
    const char *path = learn == NULL ? "" : (*env)->GetStringUTFChars(env, learn, NULL);
    const char *ed = edits == NULL ? "" : (*env)->GetStringUTFChars(env, edits, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_analyze(buf, w, h, path, ed, &out_len);
    if (learn != NULL) (*env)->ReleaseStringUTFChars(env, learn, path);
    if (edits != NULL) (*env)->ReleaseStringUTFChars(env, edits, ed);
    free(buf);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jbyteArray JNICALL
Java_com_hsh_diagrambrain_NativeBrain_cutout(JNIEnv *env, jclass cls, jbyteArray rgba,
                                             jint w, jint h) {
    (void) cls;
    jint len = 0;
    uint8_t *buf = copy_bytes(env, rgba, &len);
    int32_t out_len = 0;
    uint8_t *out = dg_cutout(buf, w, h, &out_len);
    free(buf);
    return byte_array(env, out, out_len);
}

JNIEXPORT jbyteArray JNICALL
Java_com_hsh_diagrambrain_NativeBrain_redrawPng(JNIEnv *env, jclass cls, jbyteArray rgba,
                                                jint w, jint h, jstring learn, jstring edits) {
    (void) cls;
    jint len = 0;
    uint8_t *buf = copy_bytes(env, rgba, &len);
    const char *path = learn == NULL ? "" : (*env)->GetStringUTFChars(env, learn, NULL);
    const char *ed = edits == NULL ? "" : (*env)->GetStringUTFChars(env, edits, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_redraw_png(buf, w, h, path, ed, &out_len);
    if (learn != NULL) (*env)->ReleaseStringUTFChars(env, learn, path);
    if (edits != NULL) (*env)->ReleaseStringUTFChars(env, edits, ed);
    free(buf);
    return byte_array(env, out, out_len);
}

JNIEXPORT jbyteArray JNICALL
Java_com_hsh_diagrambrain_NativeBrain_redrawSvg(JNIEnv *env, jclass cls, jbyteArray rgba,
                                                jint w, jint h, jstring learn, jstring edits) {
    (void) cls;
    jint len = 0;
    uint8_t *buf = copy_bytes(env, rgba, &len);
    const char *path = learn == NULL ? "" : (*env)->GetStringUTFChars(env, learn, NULL);
    const char *ed = edits == NULL ? "" : (*env)->GetStringUTFChars(env, edits, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_redraw_svg(buf, w, h, path, ed, &out_len);
    if (learn != NULL) (*env)->ReleaseStringUTFChars(env, learn, path);
    if (edits != NULL) (*env)->ReleaseStringUTFChars(env, edits, ed);
    free(buf);
    return byte_array(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_sample(JNIEnv *env, jclass cls, jint idx) {
    (void) cls;
    int32_t out_len = 0;
    uint8_t *out = dg_sample(idx, &out_len);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jboolean JNICALL
Java_com_hsh_diagrambrain_NativeBrain_learn(JNIEnv *env, jclass cls, jstring path, jstring line) {
    (void) cls;
    const char *p = (*env)->GetStringUTFChars(env, path, NULL);
    const char *l = (*env)->GetStringUTFChars(env, line, NULL);
    jint ok = dg_learn(p, l);
    (*env)->ReleaseStringUTFChars(env, path, p);
    (*env)->ReleaseStringUTFChars(env, line, l);
    return ok ? JNI_TRUE : JNI_FALSE;
}

/* ── v2.0.0 — 2단계(비전) 판독 · 모델 내려받기 ───────────────────────── */

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_analyzeVision(JNIEnv *env, jclass cls, jbyteArray rgba,
                                                    jint w, jint h, jstring learn, jstring edits,
                                                    jstring vision) {
    (void) cls;
    jint len = 0;
    uint8_t *buf = copy_bytes(env, rgba, &len);
    const char *path = learn == NULL ? "" : (*env)->GetStringUTFChars(env, learn, NULL);
    const char *ed = edits == NULL ? "" : (*env)->GetStringUTFChars(env, edits, NULL);
    const char *vi = vision == NULL ? "" : (*env)->GetStringUTFChars(env, vision, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_analyze_vision(buf, w, h, path, ed, vi, &out_len);
    if (learn != NULL) (*env)->ReleaseStringUTFChars(env, learn, path);
    if (edits != NULL) (*env)->ReleaseStringUTFChars(env, edits, ed);
    if (vision != NULL) (*env)->ReleaseStringUTFChars(env, vision, vi);
    free(buf);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_visionPrompt(JNIEnv *env, jclass cls, jint w, jint h) {
    (void) cls;
    int32_t out_len = 0;
    uint8_t *out = dg_vision_prompt(w, h, &out_len);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_modelPlan(JNIEnv *env, jclass cls, jstring dir) {
    (void) cls;
    const char *d = dir == NULL ? "" : (*env)->GetStringUTFChars(env, dir, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_model_plan(d, &out_len);
    if (dir != NULL) (*env)->ReleaseStringUTFChars(env, dir, d);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_modelState(JNIEnv *env, jclass cls, jstring dir) {
    (void) cls;
    const char *d = dir == NULL ? "" : (*env)->GetStringUTFChars(env, dir, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_model_state(d, &out_len);
    if (dir != NULL) (*env)->ReleaseStringUTFChars(env, dir, d);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeBrain_modelVerify(JNIEnv *env, jclass cls, jstring dir, jstring name) {
    (void) cls;
    const char *d = dir == NULL ? "" : (*env)->GetStringUTFChars(env, dir, NULL);
    const char *n = name == NULL ? "" : (*env)->GetStringUTFChars(env, name, NULL);
    int32_t out_len = 0;
    uint8_t *out = dg_model_verify(d, n, &out_len);
    if (dir != NULL) (*env)->ReleaseStringUTFChars(env, dir, d);
    if (name != NULL) (*env)->ReleaseStringUTFChars(env, name, n);
    return utf8_string(env, out, out_len);
}
