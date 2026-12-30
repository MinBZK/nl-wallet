plugins {
    kotlin("jvm") version "2.5.0"
    application
}

group = "nl.ictu.edi.wallet.uiautomation"
version = "1.0-SNAPSHOT"

repositories {
    if (System.getenv("CI") == "true" && System.getenv("CI_JOB_TAGS") == "[]") {
        maven {
            url = uri("${System.getenv("NEXUS_URL")}/repository/maven-central/")
        }
    } else {
        mavenCentral()
    }
}

kotlin {
    jvmToolchain(jdkVersion = 25)
}

val browserstackAgent = configurations.create("browserstackAgent")

dependencies {
    browserstackAgent("com.browserstack:browserstack-java-sdk:1.65.1")

    implementation(kotlin("stdlib"))

    implementation("com.codeborne:selenide-appium:7.18.2") // 7.19.0 and newer require java-client 11
    implementation("com.squareup.moshi:moshi-kotlin:1.15.2")
    implementation("io.appium:java-client:10.1.1")
    implementation("io.rest-assured:rest-assured:5.5.7")
    implementation("org.junit.jupiter:junit-jupiter:5.13.4")
    implementation("org.junit-pioneer:junit-pioneer:2.3.0")
    implementation("org.junit.platform:junit-platform-suite-engine:1.13.4")
    implementation("org.slf4j:slf4j-simple:2.0.17")

    implementation(platform("io.qameta.allure:allure-bom:2.35.6"))
    implementation("io.qameta.allure:allure-junit5")
    implementation("org.json:json:20260719")
    implementation("org.tomlj:tomlj:1.1.1")
    implementation("com.google.zxing:core:3.5.3")
    implementation("com.google.zxing:javase:3.5.3")
    implementation("com.upokecenter:cbor:4.5.4")

    // Transitive dependencies of Selenium, Selenide and REST Assured, upgraded past known vulnerabilities
    implementation(platform("io.opentelemetry:opentelemetry-bom:1.68.0"))
    constraints {
        implementation("com.google.guava:guava:33.8.0-jre") {
            because("Guava before 33.7.2 is affected by CVE-2026-102554")
        }
        implementation("org.apache.commons:commons-lang3:3.22.0") {
            because("Commons Lang before 3.22.0 is affected by CVE-2026-159123, CVE-2026-159125 and CVE-2026-159126")
        }
        implementation("org.apache.httpcomponents.client5:httpclient5:5.6.6") {
            because("HttpClient 5.6 before 5.6.6 is affected by CVE-2026-135460 and CVE-2026-135461")
        }
    }
}

tasks.test {
    useJUnitPlatform {
        excludeTags("english")
    }
}

tasks.register<Test>("smokeTest") {
    useJUnitPlatform {
        includeTags("smoke")
        exclude("suite/**")
    }
}

tasks.register<Test>("testEnglish") {
    useJUnitPlatform {
        includeTags("english")
        exclude("suite/**")
    }
}

tasks.register<Test>("testAllAndroids") {
    useJUnitPlatform {
        includeTags("onallandroids")
        exclude("suite/**")
    }
}

tasks.withType<Test>().configureEach {
    testClassesDirs = sourceSets.test.get().output.classesDirs
    classpath = sourceSets.test.get().runtimeClasspath
    jvmArgs("--add-modules=java.instrument")
    val testConfigMap = mapOf(
        "test.config.app.identifier" to "nl.ictu.edi.wallet.latest",
        "test.config.app.path" to "",
        "test.config.device.name" to "emulator-5554",
        "test.config.platform.name" to "Android",
        "test.config.platform.version" to 14.0,
        "test.config.device.udid" to "",
        "test.config.remote" to false,
        "test.config.automation.name" to "UIAutomator2",
        "test.config.commit.sha" to "",
        "test.config.source.name" to "",
        "test.config.source.platform.name" to "",
        "test.config.source.platform.version" to "",
        "test.config.source.udid" to "",
        "test.config.source.app.path" to "",
        "test.config.destination.name" to "",
        "test.config.destination.platform.name" to "",
        "test.config.destination.platform.version" to "",
        "test.config.destination.udid" to "",
        "test.config.destination.app.path" to "",
    )
    testConfigMap.forEach { (k, v) ->
        systemProperty(k, System.getProperty(k, v.toString()))
    }

    listOf("ENABLE_A11Y_CAPTURES", "A11Y_CAPTURE_DIR").forEach { name ->
        (System.getProperty(name) ?: System.getenv(name))?.let { environment(name, it) }
    }

    if (System.getProperty("test.config.remote", "false").toBoolean()) {
        val agentProvider = CommandLineArgumentProvider {
            val jar = configurations[browserstackAgent.name].files.first {
                it.name.startsWith("browserstack-java-sdk") && it.extension == "jar"
            }
            println("Attaching BrowserStack SDK agent: ${jar.absolutePath}")
            listOf("-javaagent:${jar.absolutePath}")
        }
        jvmArgumentProviders.add(agentProvider)
    }
}
