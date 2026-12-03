package screen.card

import util.MobileActions

class CardDataIncorrectScreen : MobileActions() {

    private val title = l10n.getString("cardDataIncorrectScreenSubhead")
    private val generalBottomBackCta = l10n.getString("generalBottomBackCta")

    fun visible() = elementWithTextVisible(title)

    fun goBack() = clickElementWithText(generalBottomBackCta)
}
