package screen.security

import data.TestConfigRepository.Companion.testConfig
import domain.Platform
import util.MobileActions

class PinScreen : MobileActions() {

    private val setupSecuritySelectPinPageTitle = l10n.getString("setupSecuritySelectPinPageTitle")
    private val pinScreenHeader = l10n.getString("pinScreenHeader")
    private val confirmPinScreen = l10n.getString("setupSecurityConfirmationPageTitle")
    private val confirmRecoverPinScreen = l10n.getString("recoverPinConfirmNewPinPageTitle")
    private val personalizeConfirmPinScreen = l10n.getString("walletPersonalizeConfirmPinPageTitle")
    private val backButton = l10n.getString("generalWCAGBack")
    private val appInfoButton = l10n.getString("generalWCAGInfo")
    private val forgotPinButton = l10n.getString("pinScreenForgotPinCta")
    private val confirmPinErrorFatalCta = l10n.getString("pinConfirmationErrorDialogFatalCta")
    private val skipBiometricsCta = l10n.getString("setupBiometricsPageSkipCta")
    private val enableBiometricsCta = l10n.getString("setupBiometricsPageEnableCta")
    private val closeAlertDialogButton = l10n.getString("generalOkCta")
    private val closeIncorrectPinAlertDialogButton = l10n.getString("pinErrorDialogCloseCta")
    private val pinValidationErrorTooFewUniqueDigits = l10n.getString("pinValidationErrorDialogTooFewUniqueDigitsError")
    private val pinValidationErrorSequentialDigits = l10n.getString("pinValidationErrorDialogAscendingOrDescendingDigitsError")
    private val confirmPinErrorMismatchTitle = l10n.getString("pinConfirmationErrorDialogTitle")
    private val confirmPinErrorMismatchDescription = l10n.getString("pinConfirmationErrorDialogDescription")
    private val confirmPinErrorMismatchFatalTitle = l10n.getString("pinConfirmationErrorDialogFatalTitle")
    private val confirmPinErrorMismatchFatalDescription = l10n.getString("pinConfirmationErrorDialogFatalDescription")
    private val pinErrorDialogNonFinalRoundInitialAttempt = l10n.getString("pinErrorDialogNonFinalRoundInitialAttempt")
    private val pinErrorDialogNonFinalRoundFinalAttempt = l10n.getString("pinErrorDialogNonFinalRoundFinalAttempt")
    private val changePinScreenEnterCurrentPinTitle = l10n.getString("changePinScreenEnterCurrentPinTitle")
    private val changePinScreenSelectNewPinTitle = l10n.getString("changePinScreenSelectNewPinTitle")
    private val changePinScreenConfirmNewPinTitle = l10n.getString("changePinScreenConfirmNewPinTitle")
    private val faceIdButton = l10n.getString("biometricsFaceId")
    private val fingerprintButton = l10n.getString("biometricsFingerprint")

    fun setupPinScreenVisible() = elementWithTextVisible(setupSecuritySelectPinPageTitle)

    fun pinScreenVisible(timeoutInSeconds: Long = 5) = elementWithTextVisible(pinScreenHeader, timeoutInSeconds)

    fun confirmPinScreenVisible() = elementWithTextVisible(confirmPinScreen)

    fun confirmRecoverPinScreenVisible() = elementWithTextVisible(confirmRecoverPinScreen)

    fun personalizeConfirmPinScreenVisible() = elementWithTextVisible(personalizeConfirmPinScreen)

    fun pinKeyboardVisible(timeoutInSeconds: Long = 5) = elementWithTextVisible("1", timeoutInSeconds)

    fun enteredPinAbsent(pin: String) = !elementWithTextVisible(pin)

    fun choosePinErrorTooFewUniqueDigitsVisible() = elementWithTextVisible(pinValidationErrorTooFewUniqueDigits)

    fun choosePinErrorSequentialDigitsVisible() = elementWithTextVisible(pinValidationErrorSequentialDigits)

    fun confirmPinErrorMismatchVisible() =
        elementWithTextVisible(confirmPinErrorMismatchTitle) && elementWithTextVisible(confirmPinErrorMismatchDescription)

    fun confirmPinErrorMismatchFatalVisible() =
        elementWithTextVisible(confirmPinErrorMismatchFatalTitle) && elementWithTextVisible(confirmPinErrorMismatchFatalDescription)

    fun pinErrorDialogNonFinalRoundInitialAttemptVisible() = elementWithTextVisible(pinErrorDialogNonFinalRoundInitialAttempt)

    fun clickBackButton() = clickElementWithText(backButton)

    fun clickAppInfoButton() = clickElementWithText(appInfoButton)

    fun clickForgotPinButton() = clickElementWithText(forgotPinButton)

    fun choosePin(pin: String) = enterPin(pin)

    fun confirmPin(pin: String) {
        elementWithTextVisible(confirmPinScreen)
        Thread.sleep(ANIMATION_SETTLE_MILLIS)
        enterPin(pin)
    }

    fun enterPinToRetrievePid(pin: String) {
        switchToNativeContext()
        pinKeyboardVisible(timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)
        enterPin(pin)
    }

    fun enterPin(pin: String) {
        clickElementWithText(pin.take(1))
        withoutWaitForIdle { pin.drop(1).forEach { clickElementWithText(it.toString()) } }
    }

    fun clickConfirmPinErrorFatalCta() = clickElementWithText(confirmPinErrorFatalCta)

    fun skipBiometricsIfConfigurable() {
        if (!testConfig.remote) {
            if (elementWithTextVisible(skipBiometricsCta)) {
                clickElementWithText(skipBiometricsCta)
            }
        }
    }

    fun closeAlertDialog() = clickElementWithText(closeAlertDialogButton)

    fun closePinIncorrectAlertDialog() = clickElementWithText(closeIncorrectPinAlertDialogButton)

    fun pinErrorDialogNonFinalRoundNonFinalAttemptVisible(retriesLeft: String): Boolean {
        val selectortext = l10n.getString("pinErrorDialogNonFinalRoundNonFinalAttempt").replace("{count}", retriesLeft)
        return elementWithTextVisible(selectortext)
    }

    fun pinErrorDialogNonFinalRoundFinalAttemptVisible() = elementWithTextVisible(pinErrorDialogNonFinalRoundFinalAttempt)

    fun enterCurrentPinTitleVisible() = elementWithTextVisible(changePinScreenEnterCurrentPinTitle)

    fun selectNewPinTitleVisible() = elementWithTextVisible(changePinScreenSelectNewPinTitle)

    fun confirmNewPinTitleVisible() = elementWithTextVisible(changePinScreenConfirmNewPinTitle)

    fun enableBiometrics() {
        clickElementWithText(enableBiometricsCta)
        enterBiometric(true)
    }

    fun openBiometricLogin() {
        when (platform()) {
            Platform.IOS -> clickElementContainingText(faceIdButton)
            Platform.ANDROID -> clickElementContainingText(fingerprintButton)
        }
    }

    fun enterBiometric(match: Boolean) {
        Thread.sleep(SET_FRAME_SYNC_MAX_WAIT_MILLIS)
        performBiometricAuthentication(match)
    }

    fun biometricUnlockAvailable() = elementWithTextVisible(faceIdButton)
}
