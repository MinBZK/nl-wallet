package feature.disclosure

import helper.PidDataHelper
import helper.PidDataHelper.Field.FIRST_NAME
import helper.PidDataHelper.Field.NAME
import helper.IssuanceDataHelper
import helper.LocalizationHelper
import helper.OrganizationMetadataHelper
import helper.OrganizationMetadataHelper.Organization.MIJN_AMSTERDAM
import helper.OrganizationMetadataHelper.Organization.ONLINE_MARKETPLACE
import helper.OrganizationMetadataHelper.Organization.XYZ_BANK
import helper.RegistrationCertificateHelper
import helper.TasDataHelper
import helper.TestBase
import navigator.MenuNavigator
import navigator.screen.MenuNavigatorScreen
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.DisplayName
import org.junit.jupiter.api.Tag
import org.junit.jupiter.api.Tags
import org.junit.jupiter.api.TestInfo
import org.junit.jupiter.api.assertAll
import org.junitpioneer.jupiter.RetryingTest
import screen.dashboard.DashboardScreen
import screen.disclosure.DisclosureApproveOrganizationScreen
import screen.disclosure.SharingStoppedScreen
import screen.error.AttributesMissingErrorScreen
import screen.issuance.CardIssuanceScreen
import screen.issuance.DisclosureIssuanceScreen
import screen.menu.MenuScreen
import screen.organization.OrganizationDetailScreen
import screen.security.PinScreen
import screen.web.demo.DemoIndexWebPage
import screen.web.demo.issuer.IssuerWebPage
import screen.web.demo.rp.RelyingPartyAmsterdamWebPage
import screen.web.demo.rp.RelyingPartyJobFinderWebPage
import screen.web.demo.rp.RelyingPartyMarketplaceWebPage
import screen.web.demo.rp.RelyingPartyMonkeyBikeWebPage
import screen.web.demo.rp.RelyingPartyXyzBankWebPage

class DisclosureTests : TestBase() {

    private lateinit var indexWebPage: DemoIndexWebPage
    private lateinit var xyzBankWebPage: RelyingPartyXyzBankWebPage
    private lateinit var amsterdamWebPage: RelyingPartyAmsterdamWebPage
    private lateinit var marketPlaceWebPage: RelyingPartyMarketplaceWebPage
    private lateinit var disclosureScreen: DisclosureApproveOrganizationScreen
    private lateinit var monkeyBikeWebPage: RelyingPartyMonkeyBikeWebPage
    private lateinit var pinScreen: PinScreen
    private lateinit var l10n: LocalizationHelper
    private lateinit var tasData: TasDataHelper
    private lateinit var organizationAuthMetadata: OrganizationMetadataHelper
    private lateinit var pidData: PidDataHelper
    private lateinit var organizationDetailScreen: OrganizationDetailScreen
    private lateinit var issuerWebPage: IssuerWebPage
    private lateinit var disclosureForIssuanceScreen: DisclosureIssuanceScreen
    private lateinit var cardIssuanceScreen: CardIssuanceScreen
    private lateinit var dashboardScreen: DashboardScreen
    private lateinit var issuanceData : IssuanceDataHelper
    private lateinit var jobFinderWebPage : RelyingPartyJobFinderWebPage
    private lateinit var sharingStoppedScreen: SharingStoppedScreen
    private lateinit var attributesMissingErrorScreen: AttributesMissingErrorScreen
    private lateinit var xyzBankRegistrationCertificate: RegistrationCertificateHelper

    fun setUp(testInfo: TestInfo) {
        startDriver(testInfo)
        indexWebPage = DemoIndexWebPage()
        disclosureScreen = DisclosureApproveOrganizationScreen()
        organizationDetailScreen = OrganizationDetailScreen()
        pinScreen = PinScreen()
        xyzBankWebPage = RelyingPartyXyzBankWebPage()
        amsterdamWebPage = RelyingPartyAmsterdamWebPage()
        marketPlaceWebPage = RelyingPartyMarketplaceWebPage()
        monkeyBikeWebPage = RelyingPartyMonkeyBikeWebPage()
        issuerWebPage = IssuerWebPage()
        disclosureForIssuanceScreen = DisclosureIssuanceScreen()
        dashboardScreen = DashboardScreen()
        jobFinderWebPage = RelyingPartyJobFinderWebPage()
        cardIssuanceScreen = CardIssuanceScreen()
        sharingStoppedScreen = SharingStoppedScreen()
        attributesMissingErrorScreen = AttributesMissingErrorScreen()

        l10n = LocalizationHelper()
        tasData = TasDataHelper()
        organizationAuthMetadata = OrganizationMetadataHelper()
        pidData = PidDataHelper()
        issuanceData = IssuanceDataHelper()
        xyzBankRegistrationCertificate = RegistrationCertificateHelper()
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC15 Share data flow, Opening a bank account. MDOC")
    fun verifyDisclosureCreateAccountXyzBankMdoc(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickXyzBankMdocButton()
        xyzBankWebPage.openSameDeviceWalletFlow()
        xyzBankWebPage.switchToNativeContext()
        val sharingReason = xyzBankRegistrationCertificate.purpose()
        assertAll(
            { assertTrue(disclosureScreen.organizationNameForSharingFlowVisible(organizationAuthMetadata.getDisplayNameOfOrganization(XYZ_BANK))) },
            { assertTrue(sharingReason != null && disclosureScreen.sharingReasonVisible(sharingReason), "Sharing reason not visible") }
        )

        disclosureScreen.viewDisclosureOrganizationDetails(organizationAuthMetadata.getDisplayNameOfOrganization(XYZ_BANK))

        // The organization details are rendered from the relying party's registration certificate, so they are
        // verified against the certificate of the deployed verifier, see RegistrationCertificateHelper.
        val publicBody = xyzBankRegistrationCertificate.publicBody()
        val description = xyzBankRegistrationCertificate.description()
        val webUri = xyzBankRegistrationCertificate.websiteUri()
        val supportUri = xyzBankRegistrationCertificate.supportUri()
        val privacyPolicyUri = xyzBankRegistrationCertificate.privacyPolicyUri()
        assertAll(
            { assertTrue(organizationDetailScreen.organizationInHeaderVisible(xyzBankRegistrationCertificate.displayName()), "Organization name not visible") },
            { assertTrue(description != null && organizationDetailScreen.descriptionVisible(description), "Description '$description' not visible") },
            { assertTrue(organizationDetailScreen.legalNameVisible(xyzBankRegistrationCertificate.legalName()), "Legal name not visible") },
            {
                if (publicBody == null) {
                    assertTrue(organizationDetailScreen.organizationTypeNotVisible(), "Organization type visible")
                } else {
                    assertTrue(organizationDetailScreen.organizationTypeVisible(publicBody), "Organization type not visible")
                }
            },
            { assertTrue(organizationDetailScreen.locationVisible(xyzBankRegistrationCertificate.countryName()), "Location not visible") },
            { assertTrue(webUri != null && organizationDetailScreen.websiteVisible(webUri), "Website '$webUri' not visible") },
            { assertTrue(supportUri != null && organizationDetailScreen.supportVisible(supportUri), "Support '$supportUri' not visible") },
            { assertTrue(privacyPolicyUri != null && organizationDetailScreen.privacyStatementVisible(privacyPolicyUri), "Privacy statement '$privacyPolicyUri' not visible") },
            { assertTrue(organizationDetailScreen.organizationIdVisible(xyzBankRegistrationCertificate.organizationId()), "Organization id not visible") }
        )

        disclosureScreen.goBack()
        disclosureScreen.cancel()
        disclosureScreen.reportProblem()
        assertTrue(disclosureScreen.reportOptionSuspiciousVisible(), "Reporting option not visible")

        disclosureScreen.goBack()
        disclosureScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(xyzBankWebPage.sharedAttributeVisible(DEFAULT_BSN), "User not identified correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC15 Share data flow, Opening a bank account. SD-JWT")
    fun verifyDisclosureCreateAccountXyzBankSdJwt(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickXyzBankSdJwtButton()
        xyzBankWebPage.openSameDeviceWalletFlow()
        xyzBankWebPage.switchToNativeContext()
        assertTrue(disclosureScreen.organizationNameForSharingFlowVisible(organizationAuthMetadata.getDisplayNameOfOrganization(XYZ_BANK)))
        disclosureScreen.cancel()
        disclosureScreen.reportProblem()
        assertTrue(disclosureScreen.reportOptionSuspiciousVisible(), "Reporting option not visible")
        disclosureScreen.goBack()
        disclosureScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(xyzBankWebPage.sharedAttributeVisible(DEFAULT_BSN), "User not identified correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC18 LTC25 RP Login flow, MDOC")
    @Tags(Tag("smoke"))
    fun verifyDisclosureLoginMdoc(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        amsterdamWebPage = RelyingPartyAmsterdamWebPage()
        indexWebPage.clickAmsterdamMdocButton()
        amsterdamWebPage.openSameDeviceWalletFlow()
        amsterdamWebPage.switchToNativeContext()
        assertTrue(disclosureScreen.organizationNameForLoginFlowVisible(organizationAuthMetadata.getDisplayNameOfOrganization(MIJN_AMSTERDAM)))
        disclosureScreen.captureA11ySnapshot("DisclosureLoginApprove")

        disclosureScreen.viewLoginDisclosureDetails()
        disclosureScreen.viewDisclosureOrganizationDetails(organizationAuthMetadata.getDisplayNameOfOrganization(MIJN_AMSTERDAM))

        organizationDetailScreen.clickBackButton()
        disclosureScreen.viewSharedData("1", tasData.getPidDisplayName())
        assertTrue(disclosureScreen.bsnVisible(DEFAULT_BSN.toCharArray().joinToString(" ")), "BSN not visible")
        disclosureScreen.captureA11ySnapshot("DisclosureSharedDataDetails")

        disclosureScreen.goBack()
        assertTrue(disclosureScreen.loginDetailsVisible(), "Login details screen not visible")
        disclosureScreen.goBack()
        disclosureScreen.cancel()
        disclosureScreen.reportProblem()
        assertTrue(disclosureScreen.reportOptionSuspiciousVisible(), "Reporting option not visible")
        disclosureScreen.captureA11ySnapshot("DisclosureReportProblem")

        disclosureScreen.goBack()
        disclosureScreen.viewLoginDisclosureDetails()
        disclosureScreen.goBack()
        disclosureScreen.login()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(amsterdamWebPage.loggedInMessageVisible(), "User not logged in correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC18 LTC25 RP Login flow, SD-JWT")
    @Tags(Tag("smoke"))
    fun verifyDisclosureLoginSdJwt(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        amsterdamWebPage = RelyingPartyAmsterdamWebPage()
        indexWebPage.clickAmsterdamSdJwtButton()
        amsterdamWebPage.openSameDeviceWalletFlow()
        amsterdamWebPage.switchToNativeContext()
        assertTrue(disclosureScreen.organizationNameForLoginFlowVisible(organizationAuthMetadata.getDisplayNameOfOrganization(MIJN_AMSTERDAM)))

        disclosureScreen.viewLoginDisclosureDetails()
        disclosureScreen.viewDisclosureOrganizationDetails(organizationAuthMetadata.getDisplayNameOfOrganization(MIJN_AMSTERDAM))

        organizationDetailScreen.clickBackButton()
        disclosureScreen.viewSharedData("1", tasData.getPidDisplayName())
        assertTrue(disclosureScreen.bsnVisible(DEFAULT_BSN.toCharArray().joinToString(" ")), "BSN not visible")

        disclosureScreen.goBack()
        assertTrue(disclosureScreen.loginDetailsVisible(), "Login details screen not visible")
        disclosureScreen.goBack()
        disclosureScreen.cancel()
        disclosureScreen.reportProblem()
        assertTrue(disclosureScreen.reportOptionSuspiciousVisible(), "Reporting option not visible")

        disclosureScreen.goBack()
        disclosureScreen.viewLoginDisclosureDetails()
        disclosureScreen.goBack()
        disclosureScreen.login()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(amsterdamWebPage.loggedInMessageVisible(), "User not logged in correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC15 Share data flow")
    fun verifyDisclosureCreateAccountMarketplace(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickMarketplaceButton()
        marketPlaceWebPage.openSameDeviceWalletFlow()
        marketPlaceWebPage.switchToNativeContext()
        assertAll(
            { assertTrue(disclosureScreen.organizationInPresentationRequestHeaderVisible(organizationAuthMetadata.getDisplayNameOfOrganization(ONLINE_MARKETPLACE)), "Header is not visible") },
            { assertTrue(disclosureScreen.labelVisible(tasData.getPidClaimLabel("family_name")), "Label is not visible") },
            { assertTrue(disclosureScreen.labelVisible(tasData.getPidClaimLabel("given_name")), "Label is not visible") },
            { assertTrue(disclosureScreen.dataNotVisible(pidData.getValueByField(NAME, DEFAULT_BSN)), "data is visible") },
            { assertTrue(disclosureScreen.dataNotVisible(pidData.getValueByField(FIRST_NAME, DEFAULT_BSN)), "data is visible") },
            { assertTrue(disclosureScreen.privacyHeaderVisible(), "Description is not visible") },
            { assertTrue(disclosureScreen.privacyButtonVisible(), "Try again button is not visible") }
        )
        disclosureScreen.captureA11ySnapshot("DisclosureShareRequest")
        disclosureScreen.viewSharedData("6", tasData.getPidDisplayName())
        assertTrue(disclosureScreen.dataVisible(pidData.getValueByField(NAME, DEFAULT_BSN)), "Name not visible")
        disclosureScreen.goBack()
        disclosureScreen.cancel()
        disclosureScreen.reportProblem()
        assertTrue(disclosureScreen.reportOptionSuspiciousVisible(), "Reporting option not visible")
        disclosureScreen.goBack()
        disclosureScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(marketPlaceWebPage.welcomeMessageVisible(), "User not identified correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC10 Wallet does not contain requested attributes")
    fun verifyDisclosureCreateAccountMonkeyBike(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickMonkeyBikeButton()
        monkeyBikeWebPage.openSameDeviceWalletFlow()
        monkeyBikeWebPage.switchToNativeContext()
        assertTrue(attributesMissingErrorScreen.attributesMissingMessageVisible(), "Attributes missing message not visible")

        disclosureScreen.stopRequestAfterMissingAttributeFailure()
        assertTrue(dashboardScreen.visible(), "App dashboard not visible")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC65 User selects another card to be disclosed MDOC")
    fun verifyUserSelectCardToDisclose(testInfo: TestInfo) {
        setUp(testInfo)

        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickHollandUniversityMdocButton()
        issuerWebPage.openSameDeviceWalletFlow()

        disclosureForIssuanceScreen.switchToNativeContext()
        disclosureForIssuanceScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        cardIssuanceScreen.clickAdd2CardsButton()
        cardIssuanceScreen.clickToDashboardButton()

        dashboardScreen.clickMenuButton()
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickJobFinderButton()
        jobFinderWebPage.openSameDeviceWalletFlow()
        jobFinderWebPage.switchToNativeContext()
        disclosureScreen.clickSwapCardButton()
        disclosureScreen.captureA11ySnapshot("DisclosureSwapCard")
        val diplomas = issuanceData.getAttributeValues("university", DEFAULT_BSN, "education")
        val selectedCard = disclosureScreen.swapCardToOfferedCard(diplomas)
        disclosureScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(jobFinderWebPage.sharedAttributeVisible(selectedCard), "Attribute of selected card not visible")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC15 Share data flow, Opening a bank account. SD-JWT, extended VCT")
    fun verifyDisclosureCreateAccountXyzBankSdJwtExtendingVct(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickXyzBankSdJwtEuPidButton()
        xyzBankWebPage.openSameDeviceWalletFlow()
        xyzBankWebPage.switchToNativeContext()
        assertTrue(disclosureScreen.organizationNameForSharingFlowVisible(organizationAuthMetadata.getDisplayNameOfOrganization(XYZ_BANK)))
        disclosureScreen.share()
        pinScreen.enterPin(DEFAULT_PIN)
        disclosureScreen.goToWebsite()
        assertTrue(xyzBankWebPage.sharedAttributeVisible(pidData.getValueByField(FIRST_NAME, DEFAULT_BSN)), "User not identified correctly")
    }

    @RetryingTest(value = MAX_RETRY_COUNT, name = "{displayName} - {index}")
    @DisplayName("LTC17 Decline consent to share data")
    fun verifyDeclineConsent(testInfo: TestInfo) {
        setUp(testInfo)
        MenuNavigator().toScreen(MenuNavigatorScreen.Menu)
        MenuScreen().clickBrowserTestButton()
        indexWebPage.switchToIndexPage()
        indexWebPage.clickAmsterdamSdJwtButton()
        amsterdamWebPage.openSameDeviceWalletFlow()
        amsterdamWebPage.switchToNativeContext()
        disclosureScreen.stop()
        disclosureScreen.bottomSheetConfirmStop()
        assertTrue(disclosureScreen.stoppedPageVisible(), "sharing stopped page is not visible")
        sharingStoppedScreen.captureA11ySnapshot("SharingStopped")
        sharingStoppedScreen.close()
        assertTrue(dashboardScreen.visible(), "Dashboard not visible")
    }
}
