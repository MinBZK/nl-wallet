package screen.issuance

import util.MobileActions

class PersonalizePidPreviewScreen : MobileActions() {

    private val walletPersonalizeCheckDataOfferingPageTitle = l10n.getString("walletPersonalizeCheckDataOfferingPageTitle")
    private val renewPidCheckDetailsPageTitle = l10n.getString("renewPidCheckDetailsPageTitle")
    private val acceptButton = l10n.getString("walletPersonalizeCheckDataOfferingPageAcceptCta")
    private val acceptPidRenewalButton = l10n.getString("renewPidCheckDetailsPageAcceptCta")
    private val rejectButton = l10n.getString("walletPersonalizeCheckDataOfferingPageDeclineCtaSemanticsLabel")

    fun visible() = elementWithTextVisible(walletPersonalizeCheckDataOfferingPageTitle, NETWORK_SCREEN_TIMEOUT_SECONDS)

    fun humanReadableCardDataVisible(cardData: String) = elementContainingTextVisible(cardData)

    fun confirmButtonsVisible(): Boolean {
        scrollToElementWithText(rejectButton)
        return elementWithTextVisible(acceptButton) && elementWithTextVisible(rejectButton)
    }

    fun clickAcceptButton() {
        switchToNativeContext()
        elementWithTextVisible(walletPersonalizeCheckDataOfferingPageTitle, timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)
        scrollToEndOfScreen()
        scrollToElementWithText(acceptButton)
        clickElementWithText(acceptButton)
    }

    fun clickAcceptPidRenewalButton() {
        switchToNativeContext()
        scrollToElementWithText(acceptPidRenewalButton)
        clickElementWithText(acceptPidRenewalButton)
    }

    fun clickRejectButton() {
        scrollToElementWithText(rejectButton)
        clickElementWithText(rejectButton)
    }

    fun renewPidCardTitleVisible() =
        elementWithTextVisible(renewPidCheckDetailsPageTitle, timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)
}
