package util

import com.codeborne.selenide.WebDriverRunner.getWebDriver
import com.google.zxing.BinaryBitmap
import com.google.zxing.MultiFormatReader
import com.google.zxing.client.j2se.BufferedImageLuminanceSource
import com.google.zxing.common.HybridBinarizer
import data.TestConfigRepository.Companion.testConfig
import domain.Platform
import helper.BrowserStackHelper
import helper.LocalizationHelper
import helper.OrganizationMetadataHelper
import helper.TasDataHelper
import io.appium.java_client.AppiumBy
import io.appium.java_client.AppiumDriver
import io.appium.java_client.Setting
import io.appium.java_client.android.AndroidDriver
import io.appium.java_client.ios.IOSDriver
import org.openqa.selenium.By
import org.openqa.selenium.JavascriptExecutor
import org.openqa.selenium.OutputType
import org.openqa.selenium.TakesScreenshot
import org.openqa.selenium.TimeoutException
import org.openqa.selenium.WebDriverException
import org.openqa.selenium.WebElement
import org.openqa.selenium.interactions.PointerInput
import org.openqa.selenium.interactions.PointerInput.Origin
import org.openqa.selenium.remote.RemoteWebDriver
import org.openqa.selenium.remote.RemoteWebElement
import org.openqa.selenium.support.ui.ExpectedConditions
import org.openqa.selenium.support.ui.WebDriverWait
import java.io.File
import java.io.IOException
import java.time.Duration
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import javax.imageio.ImageIO

open class MobileActions {

    val driver = getWebDriver() as RemoteWebDriver

    protected val l10n = LocalizationHelper()
    protected val cardMetadata = TasDataHelper()
    protected val organizationAuthMetadata = OrganizationMetadataHelper()

    private fun quoteForAndroid(s: String): String =
        "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

    private fun quoteForIos(s: String): String =
        "'" + s.replace("\\", "\\\\").replace("'", "\\'") + "'"

    // NSPredicate string literals interpret escape sequences, so control characters
    // must be written as \n/\r/\t rather than embedded raw
    private fun quoteForIosPredicate(s: String): String =
        "'" + s.replace("\\", "\\\\").replace("'", "\\'")
            .replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t") + "'"

    protected fun isWebElementVisible(element: WebElement): Boolean {
        val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
        wait.until(ExpectedConditions.visibilityOf(element))
        return true
    }

    protected fun clickWebElementWithMouseEvent(element: WebElement) {
        val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
        wait.until(ExpectedConditions.elementToBeClickable(element))
        (driver as JavascriptExecutor).executeScript("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles: true}))", element)
    }

    protected fun clickWebElementWithGesture(element: WebElement) {
        val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
        wait.until(ExpectedConditions.elementToBeClickable(element))
        element.click()
    }

    protected fun findWebElement(locator: By, timeoutMillis: Long = WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS): WebElement {
        val wait = WebDriverWait(driver, Duration.ofMillis(timeoutMillis))
        wait.until(ExpectedConditions.visibilityOfElementLocated(locator))
        return driver.findElement(locator)
    }

    protected fun scrollToWebElement(locator: By): WebElement {
        val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
        val element = wait.until(ExpectedConditions.presenceOfElementLocated(locator))
        (driver as JavascriptExecutor).executeScript(
            "arguments[0].scrollIntoView({behavior: 'smooth', block: 'center'});",
            element
        )
        wait.until(ExpectedConditions.visibilityOf(element))
        return element
    }

    protected fun getTopLeftOfElementContainingText(text: String): Pair<Double, Double>? =
        try {
            val element = findElementByPartialText(text)
            val r = element.rect
            Pair(r.x.toDouble(), r.y.toDouble())
        } catch (_: Exception) {
            null
        }

    private fun findIosScrollView(): RemoteWebElement? =
        driver.findElements(AppiumBy.iOSClassChain("**/XCUIElementTypeScrollView[1]"))
            .firstOrNull() as? RemoteWebElement

    private fun iosSwipeArgs(direction: String): Map<String, Any> {
        val args = mutableMapOf<String, Any>("direction" to direction)
        findIosScrollView()?.id?.let { args["element"] = it }
        return args
    }

    private fun iosSwipe(direction: String) {
        repeat(2) {
            try {
                (driver as JavascriptExecutor).executeScript("mobile: swipe", iosSwipeArgs(direction))
                return
            } catch (_: org.openqa.selenium.StaleElementReferenceException) {
                // fall through to the next attempt with a freshly resolved scroll view
            }
        }
        (driver as JavascriptExecutor).executeScript("mobile: swipe", mapOf("direction" to direction))
    }

    private fun scrollIntoViewOnAndroid(selector: String, notFoundMessage: String): WebElement =
        try {
            driver.findElement(AppiumBy.androidUIAutomator(selector))
        } catch (_: org.openqa.selenium.NoSuchElementException) {
            throw NoSuchElementException(notFoundMessage)
        }

    fun scrollToElementWithText(text: String): WebElement {
        return when (platform()) {
            Platform.ANDROID -> {
                val quotedText = quoteForAndroid(text)
                scrollIntoViewOnAndroid(
                    "new UiScrollable(new UiSelector().scrollable(true))" +
                        ".scrollIntoView(new UiSelector().description($quotedText))",
                    "Couldn't bring '$text' into view",
                )
            }
            Platform.IOS -> {
                val quotedText = quoteForIos(text)
                val predicate = "name == $quotedText"

                repeat(8) { // cap attempts to avoid infinite loops
                    val matches = driver.findElements(AppiumBy.iOSNsPredicateString(predicate))
                    matches.firstOrNull { it.isDisplayed }?.let { return it }
                    iosSwipe("up")
                }
                throw NoSuchElementException("Couldn't bring '$text' into view")
            }
        }
    }

    fun scrollToElementContainingText(text: String): WebElement {
        return when (platform()) {
            Platform.ANDROID -> {
                val quotedText = quoteForAndroid(text)
                scrollIntoViewOnAndroid(
                    "new UiScrollable(new UiSelector().scrollable(true))" +
                        ".scrollIntoView(new UiSelector().descriptionContains($quotedText))",
                    "Couldn't bring element containing '$text' into view",
                )
            }
            Platform.IOS -> {
                val locator = By.xpath("//*[contains(@name, ${quoteForIos(text)})]")

                // Rewind toward the start of the list first and only then search forward,
                // mirroring Android's UiScrollable.scrollIntoView. Searching forward first
                // spends the whole swipe budget moving away from anything that sits above the
                // position an earlier step left the list in, and never comes back far enough.
                for (direction in listOf(TOWARDS_LIST_START, TOWARDS_LIST_END)) {
                    repeat(8) {
                        driver.findElements(locator).firstOrNull { it.isDisplayed }?.let { return it }
                        iosSwipe(direction)
                    }
                }
                throw NoSuchElementException("Couldn't bring element containing '$text' into view")
            }
        }
    }

    fun scrollToElementContainingTexts(partialTexts: List<String>) {
        when (platform()) {
            Platform.ANDROID -> {
                val regexPattern = ".*" + partialTexts.joinToString(".*") { Regex.escape(it) } + ".*"
                val quotedPattern = "\"${regexPattern.replace("\"", "\\\"")}\""
                scrollIntoViewOnAndroid(
                    "new UiScrollable(new UiSelector().scrollable(true))" +
                        ".scrollIntoView(new UiSelector().descriptionMatches($quotedPattern))",
                    "Element containing texts $partialTexts not found",
                )
            }
            Platform.IOS -> {
                // iOS renders a card's title and its status badge (e.g. the revoked label) as
                // separate elements, so no single element's name contains all the texts. Instead
                // scroll until every text is simultaneously on screen
                val locators = partialTexts.map { By.xpath("//*[contains(@name, ${quoteForIos(it)})]") }
                for (direction in listOf(TOWARDS_LIST_START, TOWARDS_LIST_END)) {
                    repeat(8) {
                        if (locators.all { loc -> driver.findElements(loc).any { it.isDisplayed } }) return
                        iosSwipe(direction)
                    }
                }
                throw NoSuchElementException("Couldn't bring element containing all of $partialTexts into view")
            }
        }
    }

    fun scrollToElementContainingTextExcludingText(includeText: String, excludeText: String): WebElement {
        return when (platform()) {
            Platform.ANDROID -> {
                val escapedInclude = Regex.escape(includeText)
                val escapedExclude = Regex.escape(excludeText)
                val regexPattern = "(?s)^(?!.*$escapedExclude).*$escapedInclude.*$"
                val quotedPattern = "\"${regexPattern.replace("\"", "\\\"")}\""
                scrollIntoViewOnAndroid(
                    "new UiScrollable(new UiSelector().scrollable(true))" +
                        ".scrollIntoView(new UiSelector().descriptionMatches($quotedPattern))",
                    "Couldn't bring element containing '$includeText' into view",
                )
            }
            Platform.IOS -> {
                val locator = By.xpath("//*[contains(@name, ${quoteForIos(includeText)})]")

                for (direction in listOf(TOWARDS_LIST_START, TOWARDS_LIST_END)) {
                    repeat(8) {
                        if (driver.findElements(locator).any { it.isDisplayed }) {
                            Thread.sleep(SCREEN_TRANSITION_MILLIS)
                            driver.findElements(locator).firstOrNull { it.isDisplayed }?.let { return it }
                        }
                        iosSwipe(direction)
                    }
                }
                throw NoSuchElementException("Couldn't bring element containing '$includeText' into view")
            }
        }
    }

    fun scrollDown(pixels: Int, durationMs: Int = 300) {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver        }

        val size = driver.manage().window().size
        val width = size.width
        val height = size.height

        val startX = width / 2
        val startY = (height * 0.60).toInt()
        val endX   = startX
        val endY   = startY - pixels  // Scroll down by moving finger up

        val finger = PointerInput(PointerInput.Kind.TOUCH, "finger")
        val swipe = org.openqa.selenium.interactions.Sequence(finger, 1)
            .addAction(finger.createPointerMove(Duration.ZERO, Origin.viewport(), startX, startY))
            .addAction(finger.createPointerDown(PointerInput.MouseButton.LEFT.asArg()))
            .addAction(finger.createPointerMove(Duration.ofMillis(durationMs.toLong()), Origin.viewport(), endX, endY))
            .addAction(finger.createPointerUp(PointerInput.MouseButton.LEFT.asArg()))

        driver.perform(listOf(swipe))
    }

    fun scrollToEndOfScreen(durationMs: Int = 300) {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver        }

        val size = driver.manage().window().size
        val width = size.width
        val height = size.height

        val startX = width / 2
        val startY = (height * 0.60).toInt()   // near bottom
        val endX   = startX
        val endY   = (height * 0.20).toInt()   // near top

        val finger = PointerInput(PointerInput.Kind.TOUCH, "finger")
        val swipe = org.openqa.selenium.interactions.Sequence(finger, 1)
            .addAction(finger.createPointerMove(Duration.ZERO, Origin.viewport(), startX, startY))
            .addAction(finger.createPointerDown(PointerInput.MouseButton.LEFT.asArg()))
            .addAction(finger.createPointerMove(Duration.ofMillis(durationMs.toLong()), Origin.viewport(), endX, endY))
            .addAction(finger.createPointerUp(PointerInput.MouseButton.LEFT.asArg()))

        driver.perform(listOf(swipe))
    }

    fun switchToWebViewContext() = when (platform()) {
        Platform.ANDROID -> switchToAndroidWebViewContext()
        Platform.IOS -> switchToIosWebViewContext()
    }

    private fun switchToAndroidWebViewContext() {
        val driver = driver as AndroidDriver
        val context = driver.context ?: ""
        if (context.startsWith(WEB_VIEW_CONTEXT_PREFIX).not()) {
            // Wait for the web view context to be available
            val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_CONTEXT_MAX_WAIT_MILLIS))
            val contextHandle = wait.until {
                val handles = driver.contextHandles
                handles.firstOrNull { it.startsWith(WEB_VIEW_CONTEXT_PREFIX) }
            }

            // Switch to the web view context
            driver.context(contextHandle)

            // Explicit timeout; waiting for the browser to be fully started and the viewport stabilized.
            // This fixes the issue where the (Chrome) browser viewport flickers back and forth between
            // the loaded web page and the browser startup screen shortly after browser startup.
            Thread.sleep(SCREEN_TRANSITION_MILLIS)

            // Switch to the last window handle (a.k.a. tab)
            val windowHandles = (driver as AppiumDriver).windowHandles
            driver.switchTo().window(windowHandles.last())
        }
    }

    // Selecting the newest page would land on the empty tab that the same-device wallet link
    // leaves behind, and entering such a page stalls until the driver gives up on it. Pick the
    // newest page that actually holds a document, and keep the current one while it is still open.
    private fun switchToIosWebViewContext(timeoutMillis: Long = WAIT_FOR_WEB_WINDOW_MAX_WAIT_MILLIS) {
        val driver = driver as IOSDriver
        val deadline = System.currentTimeMillis() + timeoutMillis
        do {
            val pages = iosWebViewPages(WAIT_FOR_CONTEXT_MAX_WAIT_MILLIS).filterNot { isBlankPage(it.url) }
            if (pages.any { it.context == (driver.context ?: "") }) return
            pages.firstOrNull()?.let { page ->
                driver.context(page.context)
                Thread.sleep(SCREEN_TRANSITION_MILLIS)
                return
            }
            Thread.sleep(ANIMATION_SETTLE_MILLIS)
        } while (System.currentTimeMillis() < deadline)
        logWebViewLandscape()
        throw TimeoutException("No web view page with a loaded document within ${timeoutMillis}ms")
    }


    // Context handles look like "WEBVIEW_<appId>.<pageId>"; page ids increase as pages are
    // opened, so among equally matching pages the highest id is the one the app just opened.
    private fun webViewPageId(handle: String): Long = handle.substringAfterLast('.').toLongOrNull() ?: 0L

    // A page without a real document (a freshly opened, still empty Safari tab) cannot run
    // JavaScript, so switching into it makes every atom block until it times out.
    private fun isBlankPage(url: String?) = url.isNullOrBlank() || url == "about:blank"

    data class WebViewPage(val context: String, val title: String?, val url: String?)

    // "mobile: getContexts" reports the page list straight from the Safari remote debugger, so
    // titles and urls are available without entering a page and executing an atom in it.
    @Suppress("UNCHECKED_CAST")
    fun iosWebViewPages(waitForWebViewMillis: Long = 0L): List<WebViewPage> {
        val contexts = (driver as JavascriptExecutor).executeScript(
            "mobile: getContexts",
            mapOf("waitForWebviewMs" to waitForWebViewMillis),
        ) as? List<Map<String, Any?>> ?: emptyList()
        return contexts
            .mapNotNull { context ->
                val id = context["id"]?.toString()?.takeIf { it.startsWith(WEB_VIEW_CONTEXT_PREFIX) }
                id?.let { WebViewPage(it, context["title"]?.toString(), context["url"]?.toString()) }
            }
            .sortedByDescending { webViewPageId(it.context) }
    }

    fun switchToWebViewWindowContaining(
        locator: By,
        timeoutMillis: Long = WAIT_FOR_WEB_WINDOW_MAX_WAIT_MILLIS,
    ) = when (platform()) {
        Platform.ANDROID -> switchToAndroidWebViewWindowContaining(locator, timeoutMillis)
        Platform.IOS -> switchToIosWebViewPageContaining(locator, timeoutMillis)
    }

    private fun switchToAndroidWebViewWindowContaining(locator: By, timeoutMillis: Long) {
        val contextDriver = driver as AndroidDriver
        try {
            WebDriverWait(driver, Duration.ofMillis(timeoutMillis))
                .ignoring(WebDriverException::class.java)
                .until {
                    contextDriver.contextHandles
                        .filter { it.startsWith(WEB_VIEW_CONTEXT_PREFIX) }
                        .sortedByDescending { webViewPageId(it) }
                        .any { context ->
                            contextDriver.context(context)
                            driver.windowHandles.any { window ->
                                driver.switchTo().window(window)
                                driver.findElements(locator).isNotEmpty()
                            }
                        }
                }
        } catch (e: TimeoutException) {
            logWebViewLandscape()
            throw e
        }
    }

    // On iOS every Safari tab is a separate page, and only the frontmost one executes JavaScript.
    // Probing them all with findElements() blocks for the full atom timeout on each background or
    // empty tab, which burns the entire budget before the page we need is reached; a flow that
    // opened a second web view therefore times out on the first one. So pick the page from the
    // remote debugger page list and only enter the pages that can hold the element at all.
    private fun switchToIosWebViewPageContaining(locator: By, timeoutMillis: Long) {
        val contextDriver = driver as IOSDriver
        val deadline = System.currentTimeMillis() + timeoutMillis
        // A tab whose web process is suspended never answers an atom, so probing it costs the
        // full webviewAtomWaitTimeout. Probe such a page once and then leave it alone, otherwise
        // a single stale tab eats the whole budget and the page we are waiting for is never
        // reached - a freshly opened tab can need well over ten seconds to leave 'about:blank'.
        val unresponsive = mutableSetOf<String>()
        var lastError: Exception? = null
        do {
            for (page in iosWebViewPages(WAIT_FOR_CONTEXT_MAX_WAIT_MILLIS)) {
                if (isBlankPage(page.url) || page.context in unresponsive) continue
                try {
                    if (contextDriver.context != page.context) contextDriver.context(page.context)
                    if (driver.findElements(locator).isNotEmpty()) return
                } catch (e: TimeoutException) {
                    println("Web view page ${page.context} (${page.url}) does not respond, skipping it")
                    unresponsive.add(page.context)
                    lastError = e
                } catch (e: WebDriverException) {
                    lastError = e
                }
            }
            Thread.sleep(ANIMATION_SETTLE_MILLIS)
        } while (System.currentTimeMillis() < deadline)
        logWebViewLandscape()
        throw TimeoutException("No web view page containing $locator within ${timeoutMillis}ms", lastError)
    }

    // Convenience function for debugging
    fun logWebViewLandscape(label: String = "webview-landscape") {
        val landscape = StringBuilder("=== Web view landscape ===\n")
        when (platform()) {
            // Reading url/title over the remote debugger would hang on exactly the pages that are
            // interesting here, so report what the page list already tells us.
            Platform.IOS -> iosWebViewPages().forEach { page ->
                landscape.appendLine("Context: ${page.context} title=${page.title} url=${page.url}")
            }
            Platform.ANDROID -> {
                val contextDriver = driver as AndroidDriver
                contextDriver.contextHandles.forEach { context ->
                    landscape.appendLine("Context: $context")
                    if (context.startsWith(WEB_VIEW_CONTEXT_PREFIX)) {
                        try {
                            contextDriver.context(context)
                            driver.windowHandles.forEach { window ->
                                driver.switchTo().window(window)
                                landscape.appendLine("  window=$window url=${driver.currentUrl} title=${driver.title}")
                            }
                        } catch (e: Exception) {
                            println("  (could not enumerate windows: ${e.message})")
                        }
                    }
                }
            }
        }
        writeArtifact(label, "txt", landscape.toString())
    }

    fun switchToNativeContext() {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver
        }
        if (driver.context != NATIVE_APP_CONTEXT) {
            driver.context(NATIVE_APP_CONTEXT)
        }
        Thread.sleep(SCREEN_TRANSITION_MILLIS)
    }

    fun acceptOpenWalletDialog(timeoutMillis: Long = 5000L) {
        switchToNativeContext()
        when (platform()) {
            Platform.ANDROID -> {
                val androidDriver = driver as AndroidDriver
                val openButton = AppiumBy.id("com.android.chrome:id/positive_button")
                val openButtonClickable = ExpectedConditions.elementToBeClickable(openButton)
                // Selenium declares the result of `apply` as non-null, but `elementToBeClickable` returns null while
                // the button is not clickable, so the comparison below is not always true
                @Suppress("SENSELESS_COMPARISON")
                WebDriverWait(driver, Duration.ofMillis(timeoutMillis)).until {
                    androidDriver.currentPackage == testConfig.appIdentifier || openButtonClickable.apply(it) != null
                }
                driver.findElements(openButton).firstOrNull()?.click()
            }
            Platform.IOS -> {
                val autoAcceptAlerts = EnvironmentUtil.getVar("IOS_ACCEPT_ALERTS").toBooleanStrictOrNull() ?: true
                if (!autoAcceptAlerts) {
                    try {
                        WebDriverWait(driver, Duration.ofMillis(timeoutMillis)).until(ExpectedConditions.alertIsPresent())
                        driver.switchTo().alert().accept()
                    } catch (e: TimeoutException) {
                        throw e
                    }
                }
            }
        }
    }

    protected fun waitForWebShadowElement(dataTestId: String) {
        val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_WEB_WINDOW_MAX_WAIT_MILLIS))
        wait.until(ExpectedConditions.presenceOfElementLocated(By.tagName("nl-wallet-button")))
        val js = driver as JavascriptExecutor
        wait.until {
            js.executeScript(
                """
                const host = document.querySelector('nl-wallet-button');
                return !!host?.shadowRoot?.querySelector('[data-testid="$dataTestId"]');
                """.trimIndent()
            ) as Boolean
        }
    }

    protected fun clickWebShadowButton(dataTestId: String) {
        waitForWebShadowElement(dataTestId)
        (driver as JavascriptExecutor).executeScript(
            """
            const host = document.querySelector('nl-wallet-button');
            const button = host.shadowRoot.querySelector('[data-testid="$dataTestId"]');
            setTimeout(() => button.click(), 0);
            """.trimIndent()
        )
    }

    protected fun clickWebShadowButtonWithGesture(dataTestId: String, vararg nativeLabels: String) {
        waitForWebShadowElement(dataTestId)
        switchToNativeContext()
        val locator = when (platform()) {
            Platform.ANDROID -> By.xpath(
                "//*[" + nativeLabels.joinToString(" or ") {
                    "contains(@text, '$it') or contains(@content-desc, '$it')"
                } + "]"
            )
            Platform.IOS -> AppiumBy.iOSNsPredicateString(
                nativeLabels.joinToString(" OR ") { "name CONTAINS ${quoteForIos(it)}" }
            )
        }
        WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
            .until(ExpectedConditions.elementToBeClickable(locator))
            .click()
    }

    fun platform(): Platform = Platform.fromString(driver.capabilities.platformName?.name ?: throw IllegalStateException("No platform name"))

    fun getElementText(element: WebElement): String {
        return when (platform()) {
            Platform.ANDROID -> element.getAttribute("contentDescription")
            Platform.IOS -> element.getAttribute("name")
        } ?: element.text
    }

    fun disableInternetConnection() {
        if (testConfig.remote) {
            val sessionId = driver.sessionId.toString()
            BrowserStackHelper.setNetwork(BROWSERSTACK_ENDPOINT, browserStackUserName, browserStackAccessKey, sessionId, "no-network" )
        } else {
            when (platform()) {
                Platform.ANDROID -> {
                    try {
                        runCommand(listOf("adb", "shell", "svc", "wifi", "disable"))
                        runCommand(listOf("adb", "shell", "svc", "data", "disable"))
                    } catch (e: IOException) {
                        e.printStackTrace()
                        throw RuntimeException("Failed to disable network via ADB", e)
                    }
                }
                Platform.IOS -> {
                    throw UnsupportedOperationException("Disabling network not supported on iOS via code. Consider using a manual toggle.")
                }
            }
        }
    }

    fun enableInternetConnection() {
        if (testConfig.remote) {
            val sessionId = driver.sessionId.toString()
            BrowserStackHelper.setNetwork(BROWSERSTACK_ENDPOINT, browserStackUserName, browserStackAccessKey, sessionId, "reset" )
        } else {
            when (platform()) {
                Platform.ANDROID -> {
                    try {
                        runCommand(listOf("adb", "shell", "svc", "wifi", "enable"))
                        runCommand(listOf("adb", "shell", "svc", "data", "enable"))
                    } catch (e: IOException) {
                        e.printStackTrace()
                        throw RuntimeException("Failed to enable network via ADB", e)
                    }
                }
                Platform.IOS -> {
                    throw UnsupportedOperationException("Re-enabling network not supported on iOS via code.")
                }
            }
        }
    }

    private fun runCommand(command: List<String>) {
        val builder = ProcessBuilder(command)
        val process = builder.start()
        process.waitFor()
    }

    fun getTextFromElementContainingText(partialText: String): String? {
        val element = try {
            findElementByPartialText(partialText)
        } catch (e: Exception) {
            println("Failed to get element text: ${e.message}")
            null
        }

        if (element == null) {
            throw NoSuchElementException("No element found containing: $partialText")
        }

        return when (platform()) {
            Platform.ANDROID -> element.getAttribute("contentDescription")
            Platform.IOS -> element.getAttribute("name")
        }
    }

    fun tapAt(x: Int, y: Int) {
        val finger = PointerInput(PointerInput.Kind.TOUCH, "finger")
        val tap = org.openqa.selenium.interactions.Sequence(finger, 1)
            .addAction(finger.createPointerMove(Duration.ZERO, Origin.viewport(), x, y))
            .addAction(finger.createPointerDown(PointerInput.MouseButton.LEFT.asArg()))
            .addAction(finger.createPointerMove(Duration.ofMillis(150), Origin.viewport(), x, y))
            .addAction(finger.createPointerUp(PointerInput.MouseButton.LEFT.asArg()))
        driver.perform(listOf(tap))
    }

    fun clickElementContainingText(partialText: String) {
        val maxAttempts = 3
        for (attempt in 1..maxAttempts) {
            try {
                findElementByPartialText(partialText).click()
                return
            } catch (e: org.openqa.selenium.StaleElementReferenceException) {
                if (attempt == maxAttempts) throw e
            }
        }
    }

    // Multiple elements can have the same label. a dashboard with two revoked cards shows two
    // identical revocation banners. Tapping a partially visible element makes XCUITest scroll it into view
    // so pick the match that is fully laid out instead.
    fun clickTallestElementContainingText(partialText: String) {
        Thread.sleep(SCREEN_TRANSITION_MILLIS)
        val locator = when (platform()) {
            Platform.ANDROID -> AppiumBy.androidUIAutomator(
                "new UiSelector().descriptionContains(${quoteForAndroid(partialText)})"
            )
            Platform.IOS -> By.xpath("//*[contains(@name, ${quoteForIos(partialText)})]")
        }
        WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS))
            .until(ExpectedConditions.presenceOfElementLocated(locator))
        val target = driver.findElements(locator)
            .filter { it.isDisplayed }
            .maxByOrNull { it.rect.height }
            ?: throw NoSuchElementException("No element found containing: $partialText")
        target.click()
    }

    fun clickElementWithText(text: String, timeoutInSeconds: Long = 5) {
        val maxAttempts = 3
        for (attempt in 1..maxAttempts) {
            try {
                findElementByText(text, timeoutInSeconds).click()
                return
            } catch (e: org.openqa.selenium.StaleElementReferenceException) {
                if (attempt == maxAttempts) throw e
            }
        }
    }

    fun elementContainingTextVisible(partialText: String, timeoutInSeconds: Long = 5): Boolean {
        return try {
            findElementByPartialText(partialText, timeoutInSeconds).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    fun elementContainingTextsVisible(partialTexts: List<String>): Boolean {
        return try {
            findElementByPartialTexts(partialTexts).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    fun elementWithTextVisible(text: String, timeoutInSeconds: Long = 5): Boolean {
        return try {
            findElementByText(text, timeoutInSeconds).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    fun elementWithDescendantAndTextAndVisible(
        descendantElementText: String,
        elementText: String
    ): Boolean {
        return try {
            findElementByDescendantElementText(descendantElementText, elementText).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    fun getTextFromAllChildElementsFromElementWithText(parentText: String): String {
        val parent = findElementByText(parentText, timeoutInSeconds = 15)
        return when (platform()) {
            Platform.ANDROID ->
                parent.findElements(By.xpath(".//*"))
                    .joinToString("") { it.getAttribute("contentDescription") ?: "" }
            Platform.IOS ->
                driver.findElements(
                    By.xpath("//*[@name=${quoteForIos(parentText)}]/following-sibling::XCUIElementTypeStaticText")
                ).joinToString("") { it.getAttribute("name") ?: "" }
        }
    }

    private fun findElementByPartialText(partialText: String, timeoutInSeconds: Long = 5): WebElement {
        val wait = WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
        return when (platform()) {
            Platform.ANDROID -> {
                val quotedText = quoteForAndroid(partialText)
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        AppiumBy.androidUIAutomator("new UiSelector().descriptionContains($quotedText)")
                    )
                )
            }
            Platform.IOS -> {
                val quotedText = quoteForIos(partialText)
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        By.xpath("//*[contains(@name, $quotedText)]")
                    )
                )
            }
        }
    }

    private fun findElementByPartialTexts(
        partialTexts: List<String>,
        timeoutInSeconds: Long = 5
    ): WebElement {
        val wait = WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
        return when (platform()) {
            Platform.ANDROID -> {
                val regexPattern = ".*" + partialTexts.joinToString(".*") { Regex.escape(it) } + ".*"
                val quotedPattern = "\"${regexPattern.replace("\"", "\\\"")}\""
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        AppiumBy.androidUIAutomator("new UiSelector().descriptionMatches($quotedPattern)")
                    )
                )
            }
            Platform.IOS -> {
                // The texts live in separate descendant elements of the card (e.g. title + status
                // badge), so match a common ancestor that contains one descendant per text rather
                // than a single element whose name contains them all.
                val xpathConditions = partialTexts.joinToString(" and ") { partialText ->
                    val quotedText = quoteForIos(partialText)
                    ".//*[contains(@name, $quotedText)]"
                }
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        By.xpath("//*[$xpathConditions]")
                    )
                )
            }
        }
    }

    fun findElementByPartialTextExcludingText(
        includeText: String,
        excludeText: String,
        timeoutInSeconds: Long = 5
    ): WebElement {
        val wait = WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
        return when (platform()) {
            Platform.ANDROID -> {
                val escapedInclude = Regex.escape(includeText)
                val escapedExclude = Regex.escape(excludeText)
                val regexPattern = "(?s)^(?!.*$escapedExclude).*$escapedInclude.*$"
                val quotedPattern = "\"${regexPattern.replace("\"", "\\\"")}\""
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        AppiumBy.androidUIAutomator("new UiSelector().descriptionMatches($quotedPattern)")
                    )
                )
            }
            Platform.IOS -> {
                val quotedInclude = quoteForIos(includeText)
                val quotedExclude = quoteForIos(excludeText)
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        By.xpath("//*[contains(@name, $quotedInclude) and not(contains(@name, $quotedExclude))]")
                    )
                )
            }
        }
    }

    fun elementContainingTextExcludingTextVisible(includeText: String, excludeText: String): Boolean {
        return try {
            findElementByPartialTextExcludingText(includeText, excludeText).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    private fun textLocator(text: String): By = when (platform()) {
        Platform.ANDROID -> AppiumBy.androidUIAutomator("new UiSelector().description(${quoteForAndroid(text)})")
        Platform.IOS -> AppiumBy.iOSNsPredicateString("name == ${quoteForIosPredicate(text)}")
    }

    private fun findElementByText(text: String, timeoutInSeconds: Long = 5): WebElement =
        WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
            .until(ExpectedConditions.presenceOfElementLocated(textLocator(text)))

    fun waitUntilTextGone(text: String, timeoutInSeconds: Long = 5) {
        WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
            .until(ExpectedConditions.invisibilityOfElementLocated(textLocator(text)))
    }

    fun <T> withoutWaitForIdle(block: () -> T): T {
        val androidDriver = driver as? AndroidDriver ?: return block()
        val previous = androidDriver.settings[Setting.WAIT_FOR_IDLE_TIMEOUT.toString()] ?: 10000
        androidDriver.setSetting(Setting.WAIT_FOR_IDLE_TIMEOUT, 0)
        try {
            return block()
        } finally {
            androidDriver.setSetting(Setting.WAIT_FOR_IDLE_TIMEOUT, previous)
        }
    }

    private fun findElementByDescendantElementText(
        descendantElementText: String,
        elementText: String
    ): WebElement {
        return when (platform()) {
            Platform.ANDROID -> {
                val quotedElementText = quoteForAndroid(elementText)
                val quotedDescendantElementText = quoteForAndroid(descendantElementText)
                driver.findElement(By.xpath("//*[@content-desc=$quotedElementText and .//*[@content-desc=$quotedDescendantElementText]]"))
            }
            Platform.IOS -> {
                val quotedElementText = quoteForIos(elementText)
                val quotedDescendantElementText = quoteForIos(descendantElementText)
                driver.findElement(By.xpath("//*[@name=$quotedElementText and .//*[@name=$quotedDescendantElementText]]"))
            }
        }
    }

    fun findElementByPartialTextAndPartialSiblingText(
        text: String,
        siblingText: String,
        timeoutInSeconds: Long = 5
    ): WebElement {
        val wait = WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
        return when (platform()) {
            Platform.ANDROID -> {
                val quotedText = quoteForAndroid(text)
                val quotedSibling = quoteForAndroid(siblingText)

                val xpath = "//*[contains(@content-desc, $quotedText) and ../*[contains(@content-desc, $quotedSibling)]]"
                wait.until(ExpectedConditions.presenceOfElementLocated(AppiumBy.xpath(xpath)))
            }

            Platform.IOS -> {
                val quotedText = quoteForIos(text)
                val quotedSibling = quoteForIos(siblingText)

                val xpath = "//*[contains(@name, $quotedText) and ../*[contains(@name, $quotedSibling)]]"
                wait.until(ExpectedConditions.presenceOfElementLocated(By.xpath(xpath)))
            }
        }
    }

    fun elementContainingTextWithSiblingVisible(partialText: String, partialSiblingText: String): Boolean {
        return try {
            findElementByPartialTextAndPartialSiblingText(partialText, partialSiblingText).isDisplayed
        } catch (e: Exception) {
            println("Element not found or error occurred: ${e.message}")
            false
        }
    }

    /** Flutter puts `attributedValue` in the content-desc on Android, and in the separate `value` attribute on iOS. */
    fun elementWithLabelAndValueVisible(label: String, value: String, timeoutInSeconds: Long = 5): Boolean {
        val xpath = when (platform()) {
            Platform.ANDROID ->
                "//*[contains(@content-desc, ${quoteForAndroid(label)}) and contains(@content-desc, ${quoteForAndroid(value)})]"
            Platform.IOS -> "//*[contains(@name, ${quoteForIos(label)}) and contains(@value, ${quoteForIos(value)})]"
        }
        return try {
            WebDriverWait(driver, Duration.ofSeconds(timeoutInSeconds))
                .until(ExpectedConditions.presenceOfElementLocated(By.xpath(xpath)))
                .isDisplayed
        } catch (e: TimeoutException) {
            println("Element with label '$label' and value '$value' not found: ${e.message}")
            false
        } catch (e: org.openqa.selenium.StaleElementReferenceException) {
            println("Element with label '$label' and value '$value' went stale: ${e.message}")
            false
        }
    }

    fun openApp() {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver
        }
        driver.activateApp(testConfig.appIdentifier)
        Thread.sleep(SCREEN_TRANSITION_MILLIS)
    }

    fun switchToBrowser() {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver        }
        when (platform()) {
            Platform.ANDROID -> driver.activateApp("com.android.chrome")
            Platform.IOS -> driver.activateApp("com.apple.mobilesafari")
        }
    }

    fun decodeQrFromBytes(bytes: ByteArray): String {
        val image = ImageIO.read(bytes.inputStream())
        val binaryBitmap = BinaryBitmap(HybridBinarizer(BufferedImageLuminanceSource(image)))
        return MultiFormatReader().decode(binaryBitmap).text
    }

    fun takeScreenshotOfElement(text: String): ByteArray {
        val element = when (platform()) {
            Platform.ANDROID -> findWebElement(By.xpath("//*[@content-desc=${quoteForAndroid(text)}]"))
            Platform.IOS -> findWebElement(AppiumBy.iOSNsPredicateString("name == ${quoteForIos(text)}"))
        }
        return (element as TakesScreenshot).getScreenshotAs(OutputType.BYTES)
    }

    // Convenience function for debugging
    fun printPageSource(label: String = "pagesource") {
        val source = (driver as AppiumDriver).pageSource
        writeArtifact(label, "xml", source)
    }

    // Gitlab job log limit is often exceeded in test runs so write to file instead
    protected fun writeArtifact(label: String, extension: String, content: String) {
        val dir = File("build/page-sources")
        dir.mkdirs()
        val timestamp = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss-SSS"))
        val file = File(dir, "$label-$timestamp.$extension")
        file.writeText(content)
    }

    fun captureA11ySnapshot(screenName: String) {
        if (EnvironmentUtil.getVar("ENABLE_A11Y_CAPTURES").toBooleanStrictOrNull() != true) return

        val platform = platform().name.lowercase()
        val safeName = screenName.trim()
            .replace(Regex("[^A-Za-z0-9-]+"), "-")
            .trim('-')
            .ifBlank { "screen" }

        val dir = File(EnvironmentUtil.getVar("A11Y_CAPTURE_DIR").ifBlank { A11Y_CAPTURE_DIR_DEFAULT })
        dir.mkdirs()

        val pageSourceFile = File(dir, "$safeName.$platform.xml")
        pageSourceFile.writeText((driver as AppiumDriver).pageSource)

        val screenshotFile = File(dir, "$safeName.$platform.png")
        screenshotFile.writeBytes((driver as TakesScreenshot).getScreenshotAs(OutputType.BYTES))

        writeA11yDeviceMetadata(dir, platform)

        println("a11y snapshot: wrote ${pageSourceFile.name} and ${screenshotFile.name} to ${dir.absolutePath}")
    }

    private fun writeA11yDeviceMetadata(dir: File, platform: String) {
        val environment = if (testConfig.remote) "browserstack" else "local-device"
        val file = File(dir, "$platform.$environment.device.json")
        if (file.exists()) return

        val densityDpi = when (platform()) {
            Platform.ANDROID -> runCatching { (driver as AndroidDriver).displayDensity }.getOrNull()
            Platform.IOS -> null
        }
        val scale = when (platform()) {
            Platform.ANDROID -> densityDpi?.let { it.toDouble() / ANDROID_DENSITY_BASE_DPI }
            Platform.IOS -> 1.0
        }
        if (scale == null || scale <= 0.0) {
            println("a11y snapshot: display density unavailable; target-size checks will need manual verification")
            return
        }

        // Read the device from the session, not testConfig: `test.config.device.name` defaults to
        // "emulator-5554" and the BrowserStack jobs never pass it.
        val model = capabilityOrNull("deviceModel") ?: testConfig.udid.ifBlank { "unknown" }
        val version = capabilityOrNull("platformVersion") ?: testConfig.platformVersion
        val unit = if (platform() == Platform.ANDROID) "px" else "pt"
        val size = driver.manage().window().size

        file.writeText(
            """
            {
              "platform": "$platform",
              "environment": "$environment",
              "geometry_unit": "$unit",
              "scale": $scale,
              "density_dpi": ${densityDpi ?: "null"},
              "screen_width": ${size.width},
              "screen_height": ${size.height},
              "device_model": "${model.jsonEscape()}",
              "platform_version": "${version.jsonEscape()}"
            }
            """.trimIndent() + "\n",
        )
        println("a11y snapshot: wrote ${file.name} (device $model, scale $scale)")
    }

    private fun capabilityOrNull(name: String) =
        (driver.capabilities.getCapability(name) as? String)?.takeIf { it.isNotBlank() }

    private fun String.jsonEscape() = replace("\\", "\\\\").replace("\"", "\\\"")

    fun putAppInBackground(seconds: Int) {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver
        }
        driver.runAppInBackground(Duration.ofSeconds(seconds.toLong()))
    }

    fun openLink(url: String) {
        val driver = driver as AppiumDriver
        driver.get(url)
        Thread.sleep(SET_FRAME_SYNC_MAX_WAIT_MILLIS)
    }

    fun startMockBleReaderApp(
        mdocQrString: String,
        timeoutSeconds: Int = 60,
        wrpacCrtFile: String? = null,
        wrpacKeyFile: String? = null,
        wrprcFile: String? = null,
        requestDocType: String? = null,
        requestAttributes: List<String> = emptyList(),
        waitForDeviceResponse: Boolean = false,
    ): Process {
        val qrPayload = mdocQrString.removePrefix("mdoc:")
        val scriptPath = File("../scripts/close_proximity/disclosure_mac_reader.swift").canonicalPath
        val cmd = mutableListOf("swift", scriptPath, "--qr-code", qrPayload, "--timeout", timeoutSeconds.toString())
        if (wrpacCrtFile != null && wrpacKeyFile != null) {
            cmd += listOf("--wrpac-crt-file", wrpacCrtFile, "--wrpac-key-file", wrpacKeyFile)
            wrprcFile?.let { cmd += listOf("--wrprc-file", it) }
            requestDocType?.let { cmd += listOf("--request-doc-type", it) }
            requestAttributes.forEach { cmd += listOf("--request-attribute", it) }
        }
        if (waitForDeviceResponse) {
            cmd += "--print-device-response-hex"
        }
        return ProcessBuilder(cmd)
            .directory(File("..").canonicalFile)
            .redirectErrorStream(true)
            .start()
    }

    fun openUrlInBrowser(url: String) {
        when (platform()) {
            Platform.ANDROID -> (driver as JavascriptExecutor).executeScript(
                "mobile: deepLink",
                mapOf("url" to url, "package" to "com.android.chrome"),
            )
            Platform.IOS -> {
                val iosDriver = driver as IOSDriver
                iosDriver.activateApp("com.apple.mobilesafari")
                val wait = WebDriverWait(driver, Duration.ofMillis(WAIT_FOR_CONTEXT_MAX_WAIT_MILLIS))
                wait.until(
                    ExpectedConditions.presenceOfElementLocated(
                        AppiumBy.iOSNsPredicateString("name == 'TabBarItemTitle'")
                    )
                ).click()
                Thread.sleep(ANIMATION_SETTLE_MILLIS)
                val editField = iosDriver.findElements(
                    AppiumBy.iOSNsPredicateString(
                        "name == 'URL' OR name == 'TabBarItemTitle' OR type == 'XCUIElementTypeTextField'"
                    )
                ).first()
                editField.sendKeys(url + "\n")
            }
        }
        Thread.sleep(SET_FRAME_SYNC_MAX_WAIT_MILLIS)
    }

    fun closeApp() {
        val driver = when (platform()) {
            Platform.ANDROID -> driver as AndroidDriver
            Platform.IOS -> driver as IOSDriver
        }
        driver.terminateApp(testConfig.appIdentifier)
    }

    fun enrollBiometrics() {
        when (platform()) {
            Platform.IOS -> (driver as JavascriptExecutor).executeScript(
                "mobile: enrollBiometric",
                mapOf("isEnabled" to true)
            )
            // Android requires navigating the system fingerprint enrollment wizard combined with ADB shell commands.
            Platform.ANDROID -> {
                val androidDriver = driver as AndroidDriver
                androidDriver.executeScript(
                    "mobile: shell",
                    mapOf("command" to "locksettings set-pin 1234")
                )
                Thread.sleep(ANIMATION_SETTLE_MILLIS)
                androidDriver.executeScript(
                    "mobile: shell",
                    mapOf("command" to "am start -a android.settings.FINGERPRINT_ENROLL")
                )
                Thread.sleep(SET_FRAME_SYNC_MAX_WAIT_MILLIS)
                androidDriver.executeScript(
                    "mobile: shell",
                    mapOf("command" to "input text 1234")
                )
                androidDriver.executeScript(
                    "mobile: shell",
                    mapOf("command" to "input keyevent 66")
                )
                Thread.sleep(SCREEN_TRANSITION_MILLIS)
                val wait = WebDriverWait(androidDriver, Duration.ofSeconds(5))
                scrollToEndOfScreen()
                Thread.sleep(ANIMATION_SETTLE_MILLIS)
                val agreeButton = wait.until(
                    ExpectedConditions.elementToBeClickable(
                        By.xpath("//*[@clickable='true' and (contains(@text,'IK GA AKKOORD') or contains(@text,'I agree'))]")
                    )
                )
                agreeButton.click()
                Thread.sleep(SCREEN_TRANSITION_MILLIS)
                repeat(3) {
                    androidDriver.fingerPrint(1)
                    Thread.sleep(ANIMATION_SETTLE_MILLIS)
                }
                Thread.sleep(ANIMATION_SETTLE_MILLIS)
                androidDriver.activateApp(testConfig.appIdentifier)
            }
        }
    }

    fun unenrollBiometrics() {
        when (platform()) {
            Platform.IOS -> (driver as JavascriptExecutor).executeScript(
                "mobile: enrollBiometric",
                mapOf("isEnabled" to false)
            )
            Platform.ANDROID -> {
                // Clearing the PIN also removes all enrolled fingerprints tied to it.
                try {
                    (driver as AndroidDriver).executeScript(
                        "mobile: shell",
                        mapOf("command" to "locksettings clear --old 1234")
                    )
                } catch (_: Exception) { }
            }
        }
    }

    fun performBiometricAuthentication(match: Boolean) {
        when (platform()) {
            Platform.ANDROID -> {
                val fingerId = if (match) 1 else 2
                (driver as AndroidDriver).fingerPrint(fingerId)
            }
            Platform.IOS -> {
                (driver as JavascriptExecutor).executeScript(
                    "mobile: sendBiometricMatch",
                    mapOf("type" to "faceId", "match" to match)
                )
            }
        }
    }

    companion object {
        const val SET_FRAME_SYNC_MAX_WAIT_MILLIS = 2000L
        const val WAIT_FOR_ELEMENT_MAX_WAIT_MILLIS = 4000L
        const val WAIT_FOR_CONTEXT_MAX_WAIT_MILLIS = 4000L
        const val WAIT_FOR_WEB_WINDOW_MAX_WAIT_MILLIS = 45_000L
        const val NETWORK_SCREEN_TIMEOUT_SECONDS = 30L
        const val DEFAULT_RESET_SLEEP = 10_000L
        const val ANIMATION_SETTLE_MILLIS = 300L
        const val SCREEN_TRANSITION_MILLIS = 1000L

        // Swipe directions, named after what they do to the scroll position rather than to the
        // finger: swiping down drags the content back towards the start of the list.
        const val TOWARDS_LIST_START = "down"
        const val TOWARDS_LIST_END = "up"

        const val WEB_VIEW_CONTEXT_PREFIX = "WEBVIEW_"
        const val NATIVE_APP_CONTEXT = "NATIVE_APP"

        // Default output directory for captureA11ySnapshot; override with A11Y_CAPTURE_DIR.
        // Under the Gradle build directory so it is transient and git-ignored.
        const val A11Y_CAPTURE_DIR_DEFAULT = "build/a11y-captures"

        // Android's density-independent pixel baseline: 160 dpi is a scale of 1.
        const val ANDROID_DENSITY_BASE_DPI = 160.0

        private val browserStackUserName = EnvironmentUtil.getVar("BROWSERSTACK_USER")
        private val browserStackAccessKey = EnvironmentUtil.getVar("BROWSERSTACK_KEY")
        private const val BROWSERSTACK_ENDPOINT = "https://api.browserstack.com/app-automate/sessions/"
    }
}

fun Process.captureOutput(): StringBuffer {
    val buffer = StringBuffer()
    Thread {
        inputStream.bufferedReader().forEachLine { line ->
            println(line)
            buffer.appendLine(line)
        }
    }.also { it.isDaemon = true; it.start() }
    return buffer
}
