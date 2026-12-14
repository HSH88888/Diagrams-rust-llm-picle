# Diagram Brain — R8 규칙

# v2.1.3 — rustls-platform-verifier 의 Kotlin 짝(인증서 검증기).
# R8 은 JNI 호출을 볼 수 없어서 이 클래스들을 "죽은 코드"로 지워 버린다.
# 그러면 4B 런타임이 Hugging Face 에 붙는 순간 클래스를 못 찾아 검증이 실패한다.
# (출처: rustls-platform-verifier README → Proguard)
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
