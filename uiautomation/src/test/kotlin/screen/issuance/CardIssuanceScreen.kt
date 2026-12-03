package screen.issuance

import io.appium.java_client.AppiumBy
import org.openqa.selenium.WebElement
import util.MobileActions

class CardIssuanceScreen : MobileActions() {

    private val portraitImageLocator = AppiumBy.accessibilityId(l10n.getString("cardValueImage"))
    private val addCardButton = l10n.getPluralString("issuanceReviewCardsPageAcceptCta", 1, mapOf("cards" to "1"))
    private val add2CardsButton = l10n.getPluralString("issuanceReviewCardsPageAcceptCta", 2, mapOf("cards" to "2"))
    private val stopButton = l10n.getString("generalBottomBackCta")
    private val viewDetailsButton = l10n.getString("issuanceReviewCardsPageShowDetailsCta")
    private val dashboardButton = l10n.getString("issuanceSuccessPageCloseCta")
    private val renewCardsSectionTitle = l10n.getPluralString("issuanceReviewCardsPageRenewSectionTitle", 2, mapOf("cards" to "2"))
    private val continueButton = l10n.getString("issuanceConfirmIssuerPageAcceptCta")


    fun portraitImageElement(): WebElement = findWebElement(portraitImageLocator)

    fun clickAddCardButton() {
        scrollToElementWithText(addCardButton)
        clickElementWithText(addCardButton)
    }

    fun addCardButtonVisible(timeoutInSeconds: Long = 20) = elementWithTextVisible(addCardButton, timeoutInSeconds)

    fun clickAdd2CardsButton() {
        elementWithTextVisible(add2CardsButton, 20)
        scrollToElementWithText(add2CardsButton)
        clickElementWithText(add2CardsButton)
    }

    fun clickBackButton() {
        scrollToElementWithText(stopButton)
        clickElementWithText(stopButton)
    }

    fun viewDetailsOfCard(cardIdentifier: String) {
        elementContainingTextVisible(cardIdentifier, 20)
        scrollToEndOfScreen()
        findElementByPartialTextAndPartialSiblingText(viewDetailsButton, cardIdentifier).click()
    }

    fun labelVisible(label: String) = elementContainingTextVisible(label)

    fun dataVisible(data: String) = elementContainingTextVisible(data)

    fun renewCardsSectionTitleVisible() =
        elementWithTextVisible(renewCardsSectionTitle, timeoutInSeconds = NETWORK_SCREEN_TIMEOUT_SECONDS)

    fun clickToDashboardButton() = clickElementWithText(dashboardButton)

    fun continueIssuance() = clickElementWithText(continueButton, NETWORK_SCREEN_TIMEOUT_SECONDS)
}
