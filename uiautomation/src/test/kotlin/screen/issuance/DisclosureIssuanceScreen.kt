package screen.issuance

import util.MobileActions
import util.MobileActions.Companion.NETWORK_SCREEN_TIMEOUT_SECONDS

class DisclosureIssuanceScreen : MobileActions() {

    private val viewDetailsButton = l10n.getString("organizationApprovePageMoreInfoIssuanceCta")
    private val goBackButton = l10n.getString("generalBottomBackCta")
    private val shareButton = l10n.getString("disclosureConfirmDataAttributesPageApproveCta")
    private val stopButton = l10n.getString("organizationApprovePageDenyCta")
    private val bottomSheetConfirmStopButton = l10n.getString("disclosureStopSheetPositiveCta")
    private val shareDisclaimer = l10n.getString("disclosureConfirmDataAttributesDisclaimer")

    fun organizationNameVisible(organizationName: String): Boolean {
        val selector = l10n.getString("organizationApprovePageIssuanceTitle").replace("{organization}", organizationName)
        return elementWithTextVisible(selector);
    }

    fun viewDetails() = clickElementWithText(viewDetailsButton)

    fun requestedAttributeVisible(attribute: String) = elementContainingTextVisible(attribute)

    fun goBack() = clickElementWithText(goBackButton)

    fun share() = clickElementWithText(shareButton)

    fun shareButtonVisible(): Boolean {
        if (!elementWithTextVisible(shareDisclaimer, NETWORK_SCREEN_TIMEOUT_SECONDS)) return false
        scrollToElementWithText(shareButton)
        return elementWithTextVisible(shareButton)
    }

    fun issuanceShareButtonVisible() = elementWithTextVisible(shareButton, NETWORK_SCREEN_TIMEOUT_SECONDS)

    fun stop() = clickElementWithText(stopButton)

    fun bottomSheetConfirmStop() = clickElementWithText(bottomSheetConfirmStopButton)
}
