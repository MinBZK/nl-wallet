package screen.demo

import util.MobileActions

class DemoScreen : MobileActions() {

    private val demoScreenTitle = l10n.getString("demoScreenTitle")
    private val continueButton = l10n.getString("demoScreenContinueCta")
    private val settingsButton = l10n.getString("demoSettingsScreenTitle")

    fun visible() = elementWithTextVisible(demoScreenTitle)

    fun clickContinueButton() = clickElementWithText(continueButton)

    fun clickSettingsButton() = clickElementWithText(settingsButton)
}
