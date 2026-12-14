pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // v2.1.3 — rustls-platform-verifier 의 Kotlin 짝(AAR). rustls 프로젝트가
        //   Maven Central 대신 GitHub 의 maven-archive 브랜치로 내놓는다.
        //   좌표: org.rustls:rustls-platform-verifier:<Cargo.lock 의 rustls-platform-verifier-android 버전>
        maven {
            url = uri("https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/")
        }
    }
}
rootProject.name = "ko-voice-fix"
include(":app")
