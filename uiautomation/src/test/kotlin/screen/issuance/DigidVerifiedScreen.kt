package screen.issuance

import util.MobileActions

/** The "You have shown who you are" screen, shown after a successful DigiD login in each flow that uses DigiD. */
class DigidVerifiedScreen : MobileActions() {

    private val personalizeTitle = l10n.getString("walletPersonalizeDigidVerifiedPageTitle")
    private val personalizeContinueButton = l10n.getString("walletPersonalizeDigidVerifiedPageContinueCta")
    private val renewPidTitle = l10n.getString("renewPidDigidVerifiedPageTitle")
    private val renewPidContinueButton = l10n.getString("renewPidDigidVerifiedPageContinueCta")
    private val recoverPinTitle = l10n.getString("recoverPinDigidVerifiedPageTitle")
    private val recoverPinContinueButton = l10n.getString("recoverPinDigidVerifiedPageContinueCta")

    fun visible() = waitForTitle(personalizeTitle)

    fun renewPidVisible() = waitForTitle(renewPidTitle)

    fun recoverPinVisible() = waitForTitle(recoverPinTitle)

    fun clickContinueButton() = clickContinue(personalizeTitle, personalizeContinueButton)

    fun clickRenewPidContinueButton() = clickContinue(renewPidTitle, renewPidContinueButton)

    fun clickRecoverPinContinueButton() = clickContinue(recoverPinTitle, recoverPinContinueButton)

    // The screen is shown once the DigiD login is verified with the backend, so allow for network latency.
    private fun waitForTitle(title: String): Boolean {
        switchToNativeContext()
        return elementWithTextVisible(title, timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)
    }

    private fun clickContinue(title: String, continueButton: String) {
        waitForTitle(title)
        clickElementWithText(continueButton)
    }
}
