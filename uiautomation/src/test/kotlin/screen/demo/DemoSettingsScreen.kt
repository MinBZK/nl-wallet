package screen.demo

import domain.Platform
import org.openqa.selenium.By
import util.MobileActions

class DemoSettingsScreen : MobileActions() {

    private val transferTitle = l10n.getString("demoSettingsScreenTransferTitle")
    private val transferToggle = l10n.getString("demoSettingsScreenTransferToggle")
    private val backButton = l10n.getString("generalBottomBackCta")

    fun visible() = elementWithTextVisible(transferTitle)

    fun toggleTransfer() = clickElementContainingText(transferToggle)

    // Assumes the transfer toggle is the only switch on this screen: it reads the first switch found.
    fun transferEnabled(): Boolean = when (platform()) {
        Platform.ANDROID -> driver.findElement(By.className("android.widget.Switch")).getAttribute("checked") == "true"
        Platform.IOS -> driver.findElement(By.className("XCUIElementTypeSwitch")).getAttribute("value") == "1"
    }

    fun clickBackButton() = clickElementWithText(backButton)
}
