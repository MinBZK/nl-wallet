pluginManagement {
    repositories {
        if (System.getenv("CI") == "true" && System.getenv("CI_JOB_TAGS") == "[]") {
            maven {
                url = uri("${System.getenv("NEXUS_URL")}/repository/logius-wallet-gradle-plugins/")
                credentials {
                    username = System.getenv("NEXUS_ROBOT_NAME")
                    password = System.getenv("NEXUS_ROBOT_SECRET")
                }
            }
        } else {
            gradlePluginPortal()
        }
    }
}

rootProject.name = "UiAutomation"
