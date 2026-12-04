package helper

import com.codeborne.selenide.WebDriverRunner
import data.TestConfigRepository.Companion.testConfig
import io.appium.java_client.AppiumDriver
import io.appium.java_client.remote.SupportsContextSwitching
import io.qameta.allure.Allure
import org.junit.jupiter.api.extension.AfterTestExecutionCallback
import org.junit.jupiter.api.extension.ExtensionContext
import org.opentest4j.TestAbortedException
import org.openqa.selenium.OutputType
import org.openqa.selenium.Platform
import java.io.ByteArrayOutputStream
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import javax.imageio.ImageIO

// On a failed attempt of a local test, attaches a screenshot, the page source and the app log of every iOS device.
// Runs before @AfterEach closes the drivers. Every capture is best-effort and never hides the failure.
class IosFailureReportExtension : AfterTestExecutionCallback {

    override fun afterTestExecution(context: ExtensionContext) {
        val error = context.executionException.orElse(null) ?: return
        // A failed assumption skips the test on purpose; junit-pioneer's retry aborts carry the failure as cause.
        if (error is TestAbortedException && error.cause == null) return
        val testInstance = context.testInstance.orElse(null)
        if (testInstance !is TwoDeviceTestBase && testConfig.remote) return
        drivers(testInstance)
            .filterValues { it.capabilities.platformName?.`is`(Platform.IOS) == true }
            .forEach { (role, driver) ->
                try {
                    attach(if (role.isEmpty()) "" else "$role: ", driver)
                } catch (e: InterruptedException) {
                    throw e
                } catch (e: Exception) {
                    println("iOS failure report for ${role.ifEmpty { "device" }} stopped: ${e.message}")
                }
            }
    }

    private fun attach(prefix: String, driver: AppiumDriver) {
        val contexts = driver as SupportsContextSwitching
        val capture = timed {
            val webPage = if (attempt { contexts.context }?.startsWith("WEBVIEW") == true) {
                attempt { driver.pageSource }.also { attempt { contexts.context("NATIVE_APP") } }
            } else null
            Capture(
                webPage = webPage,
                screenshot = attempt { driver.getScreenshotAs(OutputType.BYTES) },
                pageSource = attempt { driver.pageSource },
                appLog = attempt {
                    driver.manage().logs().get("syslog").all.map { it.message }.filter(appProcess::containsMatchIn)
                },
            )
        }
        capture.webPage?.let { Allure.addAttachment("${prefix}Web page", "text/html", it, ".html") }
        capture.screenshot?.let { png ->
            // The nightly report embeds every attachment; a JPEG is ~7x smaller. JPEG has no alpha: keep the PNG then.
            val jpg = runCatching {
                val out = ByteArrayOutputStream()
                out.takeIf { ImageIO.write(ImageIO.read(png.inputStream()), "jpg", it) }?.toByteArray()
            }.getOrNull()
            if (jpg != null) Allure.addAttachment("${prefix}Screenshot", "image/jpeg", jpg.inputStream(), ".jpg")
            else Allure.addAttachment("${prefix}Screenshot", "image/png", png.inputStream(), ".png")
        }
        capture.pageSource?.let { Allure.addAttachment("${prefix}Page source", "application/xml", it, ".xml") }
        capture.appLog?.takeIf { it.isNotEmpty() }?.takeLast(MAX_LOG_LINES)
            ?.let { Allure.addAttachment("${prefix}App log", "text/plain", it.joinToString("\n"), ".txt") }
    }

    private class Capture(
        val webPage: String?,
        val screenshot: ByteArray?,
        val pageSource: String?,
        val appLog: List<String>?,
    )

    private fun drivers(testInstance: Any?): Map<String, AppiumDriver> = when {
        testInstance is TwoDeviceTestBase -> testInstance.activeDrivers()
        WebDriverRunner.hasWebDriverStarted() ->
            listOfNotNull(WebDriverRunner.getWebDriver() as? AppiumDriver).associateBy { "" }
        else -> emptyMap()
    }

    // A hanging WebDriverAgent must not stall the job, nor block @AfterEach: a timeout cancels the capture and drops
    // everything of that device by throwing.
    private fun <T> timed(block: () -> T): T {
        val future = executor.submit(Callable(block))
        return try {
            future.get(CAPTURE_BUDGET_SECONDS, TimeUnit.SECONDS)
        } catch (e: TimeoutException) {
            future.cancel(true)
            throw TimeoutException("capture did not finish before the deadline")
        } catch (e: InterruptedException) {
            future.cancel(true)
            Thread.currentThread().interrupt()
            throw e
        }
    }

    private fun <T> attempt(block: () -> T): T? {
        if (Thread.currentThread().isInterrupted) throw InterruptedException()
        return try {
            block()
        } catch (e: InterruptedException) {
            throw e
        } catch (e: Exception) {
            println("iOS failure report: capture failed: ${e.message}")
            null
        }
    }

    companion object {
        private const val CAPTURE_BUDGET_SECONDS = 30L
        private const val MAX_LOG_LINES = 1500
        private val appProcess = Regex("""(?<![\w-])Runner[(\[]""")
        private val executor = Executors.newCachedThreadPool { Thread(it).apply { isDaemon = true } }
    }
}
