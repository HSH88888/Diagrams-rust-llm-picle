/* Diagram Brain v2.0.0 — Java(NativeVlm) ↔ Rust(diagrams_vlm) 다리.
 * 1단계 엔진(jni_shim.c)과 같은 방식: 바이트는 그대로, 글자는 UTF-8 → UTF-16.
 */
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>

int32_t dgv_version(void);
int32_t dgv_load(const char *dir);
int32_t dgv_init_android(void *env, void *context);
uint8_t *dgv_last_error(int32_t *out_len);
uint8_t *dgv_state(int32_t *out_len);
uint8_t *dgv_ask(const uint8_t *rgba, int32_t w, int32_t h, const char *prompt, int32_t *out_len);
void dgv_free(uint8_t *ptr, int32_t len);

static jstring utf8_string(JNIEnv *env, uint8_t *data, int32_t len) {
    if (data == NULL) return (*env)->NewStringUTF(env, "");
    jstring out;
    if (len == 0) {
        out = (*env)->NewStringUTF(env, "");
    } else {
        jchar *u16 = (jchar *) malloc(sizeof(jchar) * (size_t) len);
        int32_t n = 0, i = 0;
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
    dgv_free(data, len);
    return out;
}

JNIEXPORT jint JNICALL
Java_com_hsh_diagrambrain_NativeVlm_version(JNIEnv *env, jclass cls) {
    (void) env; (void) cls;
    return (jint) dgv_version();
}

/* v2.1.3 — 안드로이드 인증서 검증(rustls-platform-verifier)을 켜는 문.
 * JNIEnv 와 Context(android.content.Context)를 그대로 Rust 에 넘긴다.
 * 0 = 성공, -1 = 실패(까닭은 lastError()). */
JNIEXPORT jint JNICALL
Java_com_hsh_diagrambrain_NativeVlm_initContext(JNIEnv *env, jclass cls, jobject context) {
    (void) cls;
    return (jint) dgv_init_android((void *) env, (void *) context);
}

JNIEXPORT jint JNICALL
Java_com_hsh_diagrambrain_NativeVlm_load(JNIEnv *env, jclass cls, jstring dir) {
    (void) cls;
    const char *d = dir == NULL ? "" : (*env)->GetStringUTFChars(env, dir, NULL);
    jint rc = dgv_load(d);
    if (dir != NULL) (*env)->ReleaseStringUTFChars(env, dir, d);
    return rc;
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeVlm_lastErrorNative(JNIEnv *env, jclass cls) {
    (void) cls;
    int32_t out_len = 0;
    uint8_t *out = dgv_last_error(&out_len);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeVlm_state(JNIEnv *env, jclass cls) {
    (void) cls;
    int32_t out_len = 0;
    uint8_t *out = dgv_state(&out_len);
    return utf8_string(env, out, out_len);
}

JNIEXPORT jstring JNICALL
Java_com_hsh_diagrambrain_NativeVlm_ask(JNIEnv *env, jclass cls, jbyteArray rgba, jint w, jint h, jstring prompt) {
    (void) cls;
    jint len = (*env)->GetArrayLength(env, rgba);
    uint8_t *buf = (uint8_t *) malloc((size_t) (len > 0 ? len : 1));
    if (buf == NULL) return (*env)->NewStringUTF(env, "{\"error\":\"out of memory\"}");
    (*env)->GetByteArrayRegion(env, rgba, 0, len, (jbyte *) buf);
    const char *p = prompt == NULL ? "" : (*env)->GetStringUTFChars(env, prompt, NULL);
    int32_t out_len = 0;
    uint8_t *out = dgv_ask(buf, w, h, p, &out_len);
    if (prompt != NULL) (*env)->ReleaseStringUTFChars(env, prompt, p);
    free(buf);
    return utf8_string(env, out, out_len);
}
