package screen.security

import util.MobileActions

class RecoverPinSuccesScreen : MobileActions() {

    private val title = l10n.getString("recoverPinSuccessPageTitle")
    private val toOverviewButton = l10n.getString("recoverPinSuccessPageToOverviewCta")

    fun visible() = elementWithTextVisible(title, timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)

    fun clickToOverviewButton() = clickElementWithText(toOverviewButton)
}
