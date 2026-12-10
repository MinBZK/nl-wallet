package feature.openapp

import helper.TestBase
import navigator.OnboardingNavigator
import navigator.screen.OnboardingNavigatorScreen
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.DisplayName
import org.junit.jupiter.api.MethodOrderer
import org.junit.jupiter.api.Tag
import org.junit.jupiter.api.Tags
import org.junit.jupiter.api.TestInfo
import org.junit.jupiter.api.TestMethodOrder
import org.junitpioneer.jupiter.RetryingTest
import screen.demo.DemoScreen
import screen.demo.DemoSettingsScreen
import screen.introduction.IntroductionScreen
import screen.issuance.PersonalizeInformScreen
import screen.security.PinScreen

@TestMethodOrder(MethodOrderer.DisplayName::class)
@DisplayName("UC1.2 Open the App")
class OpenAppTests : TestBase() {

    private lateinit var introductionScreen: IntroductionScreen
    private lateinit var pinScreen: PinScreen
    private lateinit var personalizeInformScreen: PersonalizeInformScreen
    private lateinit var demoScreen: DemoScreen
    private lateinit var demoSettingsScreen: DemoSettingsScreen

    fun setUp(testInfo: TestInfo) {
        startDriver(testInfo)
        introductionScreen = IntroductionScreen()
        pinScreen = PinScreen()
        personalizeInformScreen = PersonalizeInformScreen()
        demoScreen = DemoScreen()
        demoSettingsScreen = DemoSettingsScreen()
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC32 If the device language is set to Dutch, then the app starts in Dutch.")
    fun verifyDutchLanguage(testInfo: TestInfo) {
        setUp(testInfo)
        OnboardingNavigator().toScreen(OnboardingNavigatorScreen.Introduction)
        assertTrue(introductionScreen.nextButtonTextVisible("Volgende"))
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @Tags(Tag("english"))
    @DisplayName("LTC32 If the device language is set to English, then the app starts in English.")
    fun verifyEnglishLanguage(testInfo: TestInfo) {
        setUp(testInfo)
        OnboardingNavigator().toScreen(OnboardingNavigatorScreen.Introduction)
        assertTrue(introductionScreen.nextButtonTextVisible("Next"))
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC34 Wallet not created when app is opened, PIN has not been setup")
    fun verifyOpenAppWithoutPinSetup(testInfo: TestInfo) {
        setUp(testInfo)
        OnboardingNavigator().toScreen(OnboardingNavigatorScreen.SecurityChoosePin)
        pinScreen.closeApp()
        pinScreen.openApp()
        assertTrue(demoScreen.visible(), "Demo screen not visible")
        demoScreen.captureA11ySnapshot("DemoScreen")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC34 Wallet not created when app is opened, PID has not been issued")
    fun verifyOpenAppWithoutPID(testInfo: TestInfo) {
        setUp(testInfo)
        OnboardingNavigator().toScreen(OnboardingNavigatorScreen.PersonalizeConfirmIssuance)
        personalizeInformScreen.closeApp()
        personalizeInformScreen.openApp()
        assertTrue(pinScreen.pinScreenVisible(), "Pin screen not visible")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("Demo settings can be opened from the demo screen, moving NL Wallet is off by default")
    fun verifyDemoSettings(testInfo: TestInfo) {
        setUp(testInfo)
        assertTrue(demoScreen.visible(), "Demo screen not visible")
        demoScreen.clickSettingsButton()
        assertTrue(demoSettingsScreen.visible(), "Demo settings screen not visible")
        assertFalse(demoSettingsScreen.transferEnabled(), "Transfer is enabled by default")
        demoSettingsScreen.captureA11ySnapshot("DemoSettingsScreen")
        demoSettingsScreen.toggleTransfer()
        assertTrue(demoSettingsScreen.transferEnabled(), "Transfer is not enabled after toggling")
        demoSettingsScreen.clickBackButton()
        assertTrue(demoScreen.visible(), "Demo screen not visible after going back")
    }
}
