plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.hsh.diagrambrain"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.hsh.diagrambrain"
        minSdk = 26
        targetSdk = 34
        versionCode = 10
        versionName = "2.1.2"
        resourceConfigurations += listOf("ko", "en")
        // 엔진(.so)은 폰(arm64)에만 싣는다
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    signingConfigs {
        create("dgb") {
            storeFile = file("diagram-brain.keystore")
            storePassword = "diagrambrain2026"
            keyAlias = "diagrambrain"
            keyPassword = "diagrambrain2026"
            // v2 + v3 — 폰이 어느 쪽으로 검사해도 같은 키로 검증된다
            enableV2Signing = true
            enableV3Signing = true
        }
    }

    buildTypes {
        getByName("debug") {
            if (file("diagram-brain.keystore").exists()) signingConfig = signingConfigs.getByName("dgb")
        }
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // 서명키는 저장소에 올리지 않는다. 키가 없는 곳(자동 빌드)에서는 서명 없이 빌드한다
            if (file("diagram-brain.keystore").exists()) signingConfig = signingConfigs.getByName("dgb")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }

    buildFeatures { compose = true }

    testOptions {
        unitTests.isIncludeAndroidResources = true
        unitTests.all {
            it.maxParallelForks = 1
            it.jvmArgs("-XX:ActiveProcessorCount=2", "-XX:MaxMetaspaceSize=512m", "-Xmx1500m")
            System.getenv("HOME")?.let { h -> it.systemProperty("user.home", h) }
            it.maxHeapSize = "2g"
            // 컴퓨터용 엔진(rust/build.sh --host) — 화면 시험이 JNI 다리를 그대로 지난다
            it.systemProperty("java.library.path", file("$rootDir/build/host-lib").absolutePath)
            val tmp = file("$rootDir/build/tmp-test").apply { mkdirs() }
            it.systemProperty("java.io.tmpdir", tmp.absolutePath)
            // Robolectric 의 android-all jar — 있으면 그것만 쓰고(오프라인), 없으면(CI 첫 빌드) 받아 오게 둔다
            val robodir = file("$rootDir/build/robolectric").apply { mkdirs() }
            val hasRoboJar = robodir.listFiles()?.any { it.name.endsWith(".jar") } == true
            it.systemProperty("robolectric.dependency.dir", robodir.absolutePath)
            it.systemProperty("robolectric.offline", if (hasRoboJar) "true" else "false")
        }
    }

    packaging {
        resources.excludes += setOf("META-INF/*.kotlin_module")
    }
}

dependencies {
    val bom = platform("androidx.compose:compose-bom:2024.09.00")
    implementation(bom)
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.activity:activity-compose:1.9.2")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.6")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    debugImplementation("androidx.compose.ui:ui-tooling")

    testImplementation(bom)
    testImplementation("junit:junit:4.13.2")
    testImplementation("androidx.test.ext:junit:1.2.1")
    testImplementation("org.robolectric:robolectric:4.13")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
