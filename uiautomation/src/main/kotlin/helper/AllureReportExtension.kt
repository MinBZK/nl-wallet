package helper

import io.qameta.allure.Allure
import org.junit.jupiter.api.extension.AfterTestExecutionCallback
import org.junit.jupiter.api.extension.ExtensionContext

class AllureReportExtension : AfterTestExecutionCallback {

    override fun afterTestExecution(context: ExtensionContext) {
        Allure.getLifecycle().updateTestCase { result ->
            result.parameters.filter { it.name == "UniqueId" }.forEach { it.excluded = true }
        }
        System.getenv("CI_JOB_URL")?.let { Allure.link("GitLab job", it) }
    }
}
