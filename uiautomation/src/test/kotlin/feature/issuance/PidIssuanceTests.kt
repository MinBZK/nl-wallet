package feature.issuance

import data.TestConfigRepository.Companion.testConfig
import domain.Platform
import helper.PidDataHelper
import helper.PidDataHelper.Field.CITY
import helper.PidDataHelper.Field.FIRST_NAME
import helper.PidDataHelper.Field.HOUSE_NUMBER
import helper.PidDataHelper.Field.NAME
import helper.PidDataHelper.Field.POSTAL_CODE
import helper.PidDataHelper.Field.STREET
import helper.TestBase
import navigator.OnboardingNavigator
import navigator.screen.OnboardingNavigatorScreen
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Assumptions.assumeTrue
import org.junit.jupiter.api.DisplayName
import org.junit.jupiter.api.MethodOrderer
import org.junit.jupiter.api.TestInfo
import org.junit.jupiter.api.TestMethodOrder
import org.junit.jupiter.api.assertAll
import org.junitpioneer.jupiter.RetryingTest
import screen.dashboard.DashboardScreen
import screen.error.NoInternetErrorScreen
import screen.issuance.DigidVerifiedScreen
import screen.issuance.PersonalizeAuthenticatingWithDigidScreen
import screen.issuance.PersonalizeInformScreen
import screen.issuance.PersonalizePidDataIncorrectScreen
import screen.issuance.PersonalizePidPreviewScreen
import screen.issuance.PersonalizeSuccessScreen
import screen.issuance.StartTransferWalletScreen
import screen.security.PinScreen
import screen.web.digid.DigidLoginMockWebPage
import util.MobileActions.Companion.NETWORK_SCREEN_TIMEOUT_SECONDS

@TestMethodOrder(MethodOrderer.DisplayName::class)
@DisplayName("UC 3.1 Obtain PID")
class PidIssuanceTests : TestBase() {

    private lateinit var personalizeInformScreen: PersonalizeInformScreen
    private lateinit var personalizeAuthenticatingWithDigidScreen: PersonalizeAuthenticatingWithDigidScreen
    private lateinit var personalizePidDataIncorrectScreen: PersonalizePidDataIncorrectScreen
    private lateinit var digidLoginMockWebPage: DigidLoginMockWebPage
    private lateinit var digidVerifiedScreen: DigidVerifiedScreen
    private lateinit var personalizePidPreviewScreen: PersonalizePidPreviewScreen
    private lateinit var personalizeSuccessScreen: PersonalizeSuccessScreen
    private lateinit var dashboardScreen: DashboardScreen
    private lateinit var pinScreen: PinScreen
    private lateinit var noInternetErrorScreen: NoInternetErrorScreen
    private lateinit var startTransferWalletScreen: StartTransferWalletScreen

    private lateinit var pidData: PidDataHelper

    fun setUp(testInfo: TestInfo) {
        startDriver(testInfo)
        OnboardingNavigator().toScreen(OnboardingNavigatorScreen.PersonalizeInform)

        personalizeInformScreen = PersonalizeInformScreen()
        personalizeAuthenticatingWithDigidScreen = PersonalizeAuthenticatingWithDigidScreen()
        personalizePidDataIncorrectScreen = PersonalizePidDataIncorrectScreen()
        digidLoginMockWebPage = DigidLoginMockWebPage()
        digidVerifiedScreen = DigidVerifiedScreen()
        personalizePidPreviewScreen = PersonalizePidPreviewScreen()
        personalizeSuccessScreen = PersonalizeSuccessScreen()
        pinScreen = PinScreen()
        dashboardScreen = DashboardScreen()
        noInternetErrorScreen = NoInternetErrorScreen()
        startTransferWalletScreen = StartTransferWalletScreen()

        pidData = PidDataHelper()
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC1 PID issuance happy flow")
    fun verifyPersonalizeInformScreen(testInfo: TestInfo) {
        setUp(testInfo)
        assertTrue(personalizeInformScreen.visible(), "personalize inform screen is not visible")
        assertTrue(personalizeInformScreen.digidWebsiteButtonVisible(), "digid button is not visible")

        personalizeInformScreen.clickDigidLoginButton()
        digidLoginMockWebPage.switchToWebViewContext()
        digidLoginMockWebPage.login(DEFAULT_BSN)

        assertTrue(digidVerifiedScreen.visible(), "digid verified screen is not visible")
        digidVerifiedScreen.captureA11ySnapshot("PersonalizeDigidVerified")
        digidVerifiedScreen.clickContinueButton()
        pinScreen.enterPinToRetrievePid(DEFAULT_PIN)
        assertAll(
            { assertTrue(personalizePidPreviewScreen.visible(), "personalize pid preview screen is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(FIRST_NAME, DEFAULT_BSN)), "first name is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(NAME, DEFAULT_BSN)), "name is not visible") },
        )
        personalizePidPreviewScreen.captureA11ySnapshot("PersonalizePidPreview")

        personalizePidPreviewScreen.scrollToEndOfScreen()
        assertAll(
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(DEFAULT_BSN.toCharArray().joinToString(" ")), "bsn is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(POSTAL_CODE, DEFAULT_BSN)), "postal code is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(STREET, DEFAULT_BSN)), "street is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(CITY, DEFAULT_BSN)), "city is not visible") },
            { assertTrue(personalizePidPreviewScreen.humanReadableCardDataVisible(pidData.getValueByField(HOUSE_NUMBER, DEFAULT_BSN)), "house number is not visible") },
            { assertTrue(personalizePidPreviewScreen.confirmButtonsVisible(), "confirm buttons are not visible") }
        )
        personalizePidPreviewScreen.captureA11ySnapshot("PersonalizePidPreviewBottom")

        personalizePidPreviewScreen.clickAcceptButton()
        assertTrue(pinScreen.personalizeConfirmPinScreenVisible(), "confirm screen not visible")
        pinScreen.captureA11ySnapshot("PersonalizeConfirmPin")

        pinScreen.enterPin(DEFAULT_PIN)
        startTransferWalletScreen.createNewWallet()
        assertAll(
            { assertTrue(personalizeSuccessScreen.visible(), "personalize loading screen is not visible") },
            { assertTrue(personalizeSuccessScreen.successMessageVisible(), "success text is not visible") },
            { assertTrue(personalizeSuccessScreen.cardVisible(), "card not visible") }
        )
        personalizeSuccessScreen.captureA11ySnapshot("PersonalizeSuccess")

        personalizeSuccessScreen.clickNextButton()
        assertTrue(dashboardScreen.visible(), "dashboard screen is not visible")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC3 Authentication with auth server fails")
    fun verifySessionCanceledScreen(testInfo: TestInfo) {
        setUp(testInfo)
        personalizeInformScreen.clickDigidLoginButton()
        digidLoginMockWebPage.switchToWebViewContext()
        digidLoginMockWebPage.loginWithFakeBsn()
        personalizeAuthenticatingWithDigidScreen.switchToNativeContext()
        assertAll(
            { assertTrue(personalizeAuthenticatingWithDigidScreen.loginFailedMessageVisible(), "message is not visible") },
            { assertTrue(personalizeAuthenticatingWithDigidScreen.goToDigiDSiteButtonVisible(), "go to digid site button is not visible") },
            { assertTrue(personalizeAuthenticatingWithDigidScreen.tryAgainButtonVisible(), "try again button is not visible") },
        )
        personalizeAuthenticatingWithDigidScreen.captureA11ySnapshot("PersonalizeDigidLoginFailed")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC4 User rejects issued attributes")
    fun verifyBackButton(testInfo: TestInfo) {
        setUp(testInfo)
        personalizeInformScreen.clickDigidLoginButton()
        digidLoginMockWebPage.switchToWebViewContext()
        digidLoginMockWebPage.login(DEFAULT_BSN)
        digidVerifiedScreen.clickContinueButton()
        pinScreen.enterPinToRetrievePid(DEFAULT_PIN)

        PersonalizePidPreviewScreen().clickRejectButton()
        assertTrue(personalizePidDataIncorrectScreen.visible(), "personalize pid data incorrect screen is not visible")
        personalizePidDataIncorrectScreen.captureA11ySnapshot("PersonalizePidDataIncorrect")
        personalizePidDataIncorrectScreen.clickBottomPrimaryButton()
        assertTrue(personalizeInformScreen.visible(), "personalize inform screen is not visible")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC2 Issuance fails")
    fun pidIssuanceFails(testInfo: TestInfo) {
        // Network toggling is only implemented for Android (via adb). On real iOS
        // devices it requires the RemoteXPC tunnel / condition inducer.
        assumeTrue(testConfig.platform == Platform.ANDROID, "Skipping on iOS: network toggling not supported")
        setUp(testInfo)
        personalizeInformScreen.clickDigidLoginButton()
        digidLoginMockWebPage.switchToWebViewContext()
        digidLoginMockWebPage.login(DEFAULT_BSN)

        digidVerifiedScreen.clickContinueButton()
        assertTrue(pinScreen.pinKeyboardVisible(timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS), "pin keyboard is not visible")
        pinScreen.disableInternetConnection()
        pinScreen.enterPin(DEFAULT_PIN)
        assertAll(
            { assertTrue(noInternetErrorScreen.headlineVisible(), "headline is not visible") },
            { assertTrue(noInternetErrorScreen.descriptionVisible(), "description is not visible") },
            { assertTrue(noInternetErrorScreen.tryAgainButtonVisible(), "try again button is not visible") },
        )
        noInternetErrorScreen.captureA11ySnapshot("NoInternetError")
        noInternetErrorScreen.enableInternetConnection()
    }
}
