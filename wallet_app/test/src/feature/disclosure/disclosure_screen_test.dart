import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/wallet/wallet_repository.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/disclosure/disclose_card_request.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_session_type.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/app/check_is_app_initialized_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/is_biometric_login_enabled_usecase.dart';
import 'package:wallet/src/domain/usecase/disclosure/accept_disclosure_usecase.dart';
import 'package:wallet/src/domain/usecase/pin/unlock_wallet_with_pin_usecase.dart';
import 'package:wallet/src/feature/banner/cubit/banner_cubit.dart';
import 'package:wallet/src/feature/common/page/missing_attributes_page.dart';
import 'package:wallet/src/feature/common/widget/button/icon/close_icon_button.dart';
import 'package:wallet/src/feature/common/widget/centered_loading_indicator.dart';
import 'package:wallet/src/feature/disclosure/bloc/disclosure_bloc.dart';
import 'package:wallet/src/feature/disclosure/disclosure_screen.dart';
import 'package:wallet/src/feature/disclosure/page/disclosure_confirm_data_attributes_page.dart';
import 'package:wallet/src/feature/disclosure/page/disclosure_confirm_pin_page.dart';
import 'package:wallet/src/feature/disclosure/page/disclosure_stopped_page.dart';
import 'package:wallet/src/feature/disclosure/widget/disclosure_stop_sheet.dart';
import 'package:wallet/src/feature/login/login_detail_screen.dart';
import 'package:wallet/src/feature/organization/approve/organization_approve_page.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/pin/widget/pin_keyboard.dart';
import 'package:wallet/src/util/extension/string_extension.dart';
import 'package:wallet/src/util/manager/biometric_unlock_manager.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';
import '../pin/pin_page_test.dart';

class MockDisclosureBloc extends MockBloc<DisclosureEvent, DisclosureState> implements DisclosureBloc {
  @override
  StartDisclosureResult? startDisclosureResult;

  MockDisclosureBloc({this.startDisclosureResult});
}

final kSampleReadyToDiscloseResult = StartDisclosureReadyToDisclose(
  relyingParty: WalletMockData.organization,
  requestPurpose: ''.untranslated,
  sessionType: .sameDevice,
  type: .login,
  cardRequests: [],
  sharedDataWithOrganizationBefore: false,
);

void main() {
  group('goldens', () {
    testGoldens('ltc15 DisclosureInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureInitial(),
        ),
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc15 DisclosureLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureLoadInProgress(FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps)),
        ),
      );
      await screenMatchesGolden('load_in_progress.light');
    });

    testGoldens('ltc15 DisclosureCheckUrl light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureCheckUrl(),
        ),
      );
      await screenMatchesGolden('check_url.light');
    });

    testGoldens('ltc15 Stop Sheet (on top of check organization for login) dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(startDisclosureResult: kSampleReadyToDiscloseResult),
          DisclosureCheckOrganizationForLogin(
            relyingParty: WalletMockData.organization,
            sharedDataWithOrganizationBefore: true,
            sessionType: DisclosureSessionType.crossDevice,
            cardRequests: [],
          ),
        ),
        brightness: Brightness.dark,
      );
      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.organizationApprovePageDenyCta));
      await tester.pumpAndSettle();

      await screenMatchesGolden('stop_sheet.login.dark');
    });

    testGoldens('ltc15 Stop Sheet (on top of check attributes) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(startDisclosureResult: kSampleReadyToDiscloseResult),
          DisclosureConfirmDataAttributes(
            relyingParty: WalletMockData.organization,
            requestPurpose: 'requestPurpose'.untranslated,
            cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
            sessionType: DisclosureSessionType.sameDevice,
          ),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;
      await tester.scrollUntilVisible(find.text(l10n.disclosureConfirmDataAttributesPageDenyCta), 1000);
      await tester.tap(find.text(l10n.disclosureConfirmDataAttributesPageDenyCta));
      await tester.pumpAndSettle();

      await screenMatchesGolden('stop_sheet.confirm_attributes.light');
    });

    testGoldens('ltc15 DisclosureCheckOrganizationForLogin - single attribute dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureCheckOrganizationForLogin(
            relyingParty: WalletMockData.organization,
            sharedDataWithOrganizationBefore: true,
            sessionType: DisclosureSessionType.crossDevice,
            cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('check_organization_single_attribute.dark');
    });

    testGoldens('ltc15 DisclosureCheckOrganizationForLogin - multiple attributes dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureCheckOrganizationForLogin(
            relyingParty: WalletMockData.organization,
            sharedDataWithOrganizationBefore: true,
            sessionType: DisclosureSessionType.crossDevice,
            cardRequests: [
              DiscloseCardRequest.fromCard(WalletMockData.card),
              DiscloseCardRequest.fromCard(WalletMockData.altCard),
            ],
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('check_organization_multiple_attributes.dark');
    });

    testGoldens('ltc15 DisclosureCheckUrl light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureCheckUrl(),
        ),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('check_url.light.landscape');
    });

    testGoldens('ltc15 DisclosureGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureError(error: GenericError('generic', sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('generic_error.light');
    });

    testGoldens('ltc15 DisclosureConfirmPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        RepositoryProvider<AcceptDisclosureUseCase>.value(
          value: MockAcceptDisclosureUseCase(),
          child: const DisclosureScreen()
              .withState<DisclosureBloc, DisclosureState>(
                MockDisclosureBloc(),
                DisclosureConfirmPin(
                  relyingParty: WalletMockData.organization,
                  isCrossDevice: false,
                  selectedIndices: [0],
                ),
              )
              .withState<PinBloc, PinState>(
                MockPinBloc(),
                const PinEntryInProgress(0),
              ),
        ),
        providers: [RepositoryProvider<DisclosureRepository>(create: (_) => MockDisclosureRepository())],
      );
      await screenMatchesGolden('confirm_pin.light');
    });

    testGoldens('ltc15 DisclosureConfirmPin - Dutch - Small Device - 2x (a11y) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        RepositoryProvider<AcceptDisclosureUseCase>.value(
          value: MockAcceptDisclosureUseCase(),
          child: const DisclosureScreen()
              .withState<DisclosureBloc, DisclosureState>(
                MockDisclosureBloc(),
                DisclosureConfirmPin(
                  relyingParty: WalletMockData.organization,
                  isCrossDevice: false,
                  selectedIndices: [0],
                ),
              )
              .withState<PinBloc, PinState>(
                MockPinBloc(),
                const PinEntryInProgress(0),
              ),
        ),
        surfaceSize: const Size(320, 560),
        textScaleSize: 2,
        locale: const Locale('nl'),
        providers: [RepositoryProvider<DisclosureRepository>(create: (_) => MockDisclosureRepository())],
      );
      await screenMatchesGolden('confirm_pin.light.a11y.nl');
    });
    testGoldens('ltc15 DisclosureConfirmPin - Dutch - Small Device - 2x (a11y) dark - landscape', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        RepositoryProvider<AcceptDisclosureUseCase>.value(
          value: MockAcceptDisclosureUseCase(),
          child: const DisclosureScreen()
              .withState<DisclosureBloc, DisclosureState>(
                MockDisclosureBloc(),
                DisclosureConfirmPin(
                  relyingParty: WalletMockData.organization,
                  isCrossDevice: false,
                  selectedIndices: [0],
                ),
              )
              .withState<PinBloc, PinState>(
                MockPinBloc(),
                const PinEntryInProgress(0),
              ),
        ),
        surfaceSize: const Size(320, 560).flipped,
        textScaleSize: 2,
        brightness: Brightness.dark,
        locale: const Locale('nl'),
        providers: [RepositoryProvider<DisclosureRepository>(create: (_) => MockDisclosureRepository())],
      );
      await screenMatchesGolden('confirm_pin.dark.landscape.a11y.nl');
    });

    testGoldens('ltc15 DisclosureConfirmPin light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        RepositoryProvider<AcceptDisclosureUseCase>.value(
          value: MockAcceptDisclosureUseCase(),
          child: const DisclosureScreen()
              .withState<DisclosureBloc, DisclosureState>(
                MockDisclosureBloc(),
                DisclosureConfirmPin(
                  relyingParty: WalletMockData.organization,
                  isCrossDevice: false,
                  selectedIndices: [0],
                ),
              )
              .withState<PinBloc, PinState>(
                MockPinBloc(),
                const PinEntryInProgress(0),
              ),
        ),
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<DisclosureRepository>(create: (_) => MockDisclosureRepository())],
      );
      await screenMatchesGolden('confirm_pin.light.landscape');
    });

    testGoldens('ltc15 DisclosureMissingAttributes light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureMissingAttributes(
            relyingParty: WalletMockData.organization,
            missingAttributes: [MissingAttribute(label: 'missing'.untranslated)],
            isCrossDevice: false,
          ),
        ),
      );
      await screenMatchesGolden('missing_attributes.light');
    });

    testGoldens('ltc15 DisclosureConfirmDataAttributes dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureConfirmDataAttributes(
            relyingParty: WalletMockData.organization,
            cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
            requestPurpose: 'Sample reason'.untranslated,
            sessionType: DisclosureSessionType.crossDevice,
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('confirm_data_attributes.dark');
    });

    testGoldens('DisclosureConfirmDataAttributes - no purpose light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureConfirmDataAttributes(
            relyingParty: WalletMockData.organization,
            cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
            requestPurpose: const {},
            sessionType: DisclosureSessionType.crossDevice,
          ),
        ),
      );
      await screenMatchesGolden('confirm_data_attributes.no_purpose.light');
    });

    testGoldens('ltc15 DisclosureConfirmDataAttributes - full page light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        surfaceSize: const Size(375, 1100 /* tall to fit all content */),
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureConfirmDataAttributes(
            relyingParty: WalletMockData.organization,
            cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
            requestPurpose: 'Sample reason'.untranslated,
            sessionType: DisclosureSessionType.crossDevice,
          ),
        ),
        brightness: Brightness.light,
        providers: [
          RepositoryProvider<BannerCubit>(
            create: (c) => BannerCubit(
              MockObserveShowTourBannerUseCase(),
              MockObserveVersionStateUseCase(),
              MockObserveDashboardNotificationsUseCase(),
            ),
          ),
        ],
      );
      await screenMatchesGolden('confirm_data_attributes.light');
    });

    testGoldens('ltc15 DisclosureSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            isCrossDevice: false,
          ),
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc15 DisclosureSuccess (Login) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            isCrossDevice: false,
            style: .login,
          ),
        ),
      );
      await screenMatchesGolden('success.login.light');
    });

    testGoldens('ltc15 DisclosureSuccess (Close Proximity) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            isCrossDevice: false,
            style: .closeProximity,
          ),
        ),
      );
      await screenMatchesGolden('success.close_proximity.light');
    });

    testGoldens('ltc15 DisclosureSuccess (Same Device - No return url) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            isCrossDevice: false,
            style: .sameDeviceNoReturnUrl,
          ),
        ),
      );
      await screenMatchesGolden('success.same_device.no_return_url.light');
    });

    testGoldens('ltc15 DisclosureSuccess - with returnUrl light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            returnUrl: 'https://example.org',
            isCrossDevice: false,
          ),
        ),
      );
      await screenMatchesGolden('success.return_url.light');
    });

    testGoldens('ltc15 DisclosureStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureStopped(organization: WalletMockData.organization),
        ),
      );
      await screenMatchesGolden('stopped.light');
    });

    testGoldens('ltc15 DisclosureStopped - with return url dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureStopped(
            organization: WalletMockData.organization,
            returnUrl: 'https://example.org',
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('stopped.return_url.dark');
    });

    testGoldens('ltc15 DisclosureLeftFeedback light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureLeftFeedback(),
        ),
      );
      await screenMatchesGolden('left_feedback.light');
    });

    testGoldens('ltc15 DisclosureCancelledSessionError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(startDisclosureResult: kSampleReadyToDiscloseResult),
          const DisclosureError(
            error: SessionError(state: .cancelled, sourceError: 'test'),
          ),
        ),
      );
      await screenMatchesGolden('cancelled_session_error.light');
    });

    testGoldens('ltc15 Disclosure Stop Sheet light', (tester) async {
      // Inflate a state with showStopConfirmation = true.
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(startDisclosureResult: kSampleReadyToDiscloseResult),
          const DisclosureCheckUrl(),
        ),
      );
      // Find and press the close button
      final closeButtonFinder = find.byKey(kCloseIconButtonKey);
      await tester.tap(closeButtonFinder);
      await tester.pumpAndSettle();

      await screenMatchesGolden('stop_sheet.light');
    });

    testGoldens('ltc15 DisclosureSessionExpired Error light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureSessionExpired(
            error: SessionError(
              state: SessionState.expired,
              crossDevice: SessionType.crossDevice,
              canRetry: false,
              sourceError: 'expired',
            ),
            canRetry: false,
            isCrossDevice: false,
          ),
        ),
      );
      await screenMatchesGolden('session_expired_error.light');
    });

    testGoldens('ltc15 DisclosureExternalScannerError Error light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureExternalScannerError(
            error: GenericError('external_scanner', sourceError: 'external'),
          ),
        ),
      );
      await screenMatchesGolden('external_scanner_error.light');
    });

    testGoldens('ltc15 DisclosureRelyingPartyError Error light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureError(
            error: RelyingPartyError(sourceError: 'test', organizationName: WalletMockData.organization.displayName),
          ),
        ),
      );
      await screenMatchesGolden('relying_party_error.light');
    });

    testGoldens('DisclosureCloseProximityDisconnected Error light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureCloseProximityDisconnected(isLoginFlow: false),
        ),
      );
      await screenMatchesGolden('close_proximity_disconnect_error.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc15 should show the history button on the success page', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          DisclosureSuccess(
            relyingParty: WalletMockData.organization,
            event: WalletMockData.disclosureEvent,
            isCrossDevice: false,
          ),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.disclosureSuccessPageShowHistoryCta), findsOneWidget);
    });

    testWidgets('ltc15 should show the no internet error for DisclosureNetworkError(hasInternet=false)', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureError(
            error: NetworkError(hasInternet: false, sourceError: 'no internet'),
          ),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      await tester.pumpAndSettle();

      // Verify the 'no internet' checkOrgForLoginTitle is shown
      final noInternetHeadlineFinder = find.text(l10n.errorScreenNoInternetHeadline);

      expect(noInternetHeadlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'close' cta is shown
      final closeCtaFinder = find.text(l10n.generalClose);
      expect(closeCtaFinder, findsOneWidget);

      // Verify the 'close' icon is shown
      final closeIconFinder = find.byIcon(Icons.close_outlined);
      expect(closeIconFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc15 should show the server error for DisclosureNetworkError(hasInternet=true)', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureError(
            error: NetworkError(hasInternet: true, sourceError: 'server'),
          ),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      await tester.pumpAndSettle();

      // Verify the 'no internet' checkOrgForLoginTitle is shown
      final noInternetHeadlineFinder = find.text(l10n.errorScreenServerHeadline);

      expect(noInternetHeadlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'close' cta is shown
      final closeCtaFinder = find.text(l10n.generalClose);
      expect(closeCtaFinder, findsOneWidget);

      // Verify the 'close' icon is shown
      final closeIconFinder = find.byIcon(Icons.close_outlined);
      expect(closeIconFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc15 should show the generic error for CoreGenericError', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureError(error: GenericError('generic', sourceError: 'test')),
        ),
      );

      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Verify the 'something went wrong' checkOrgForLoginTitle is shown
      final headlineFinder = find.text(l10n.errorScreenGenericHeadline);

      expect(headlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'close' cta is shown
      final closeCtaFinder = find.text(l10n.generalClose);
      expect(closeCtaFinder, findsOneWidget);

      // Verify the 'close' icon is shown
      final closeIconFinder = find.byIcon(Icons.close_outlined);
      expect(closeIconFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc15 should show session expired for DisclosureSessionExpired', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureSessionExpired(
            error: SessionError(
              state: SessionState.expired,
              crossDevice: SessionType.crossDevice,
              canRetry: false,
              sourceError: 'test',
            ),
            canRetry: false,
            isCrossDevice: false,
          ),
        ),
      );

      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Verify the 'session expired' checkOrgForLoginTitle is shown
      final headlineFinder = find.text(l10n.errorScreenSessionExpiredHeadline);

      expect(headlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'close' cta is shown
      final closeCtaFinder = find.text(l10n.generalClose);
      expect(closeCtaFinder, findsOneWidget);

      // Verify the 'close' icon is shown
      final closeIconFinder = find.byIcon(Icons.close_outlined);
      expect(closeIconFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc15 should show loading text for DisclosureInitial', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureInitial(),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.disclosureLoadingTitle), findsOneWidget);
      expect(find.text(l10n.disclosureLoadingSubtitle), findsOneWidget);
    });

    testWidgets('ltc15 should show a loader for DisclosureLoadInProgress', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          MockDisclosureBloc(),
          const DisclosureLoadInProgress(FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps)),
        ),
      );

      expect(find.byType(CenteredLoadingIndicator), findsOneWidget);
    });

    testWidgets(
      'should navigate to OrganizationDetailScreen when show details is pressed',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureCheckOrganizationForLogin(
              relyingParty: WalletMockData.organization,
              sharedDataWithOrganizationBefore: false,
              sessionType: DisclosureSessionType.sameDevice,
              cardRequests: [],
            ),
          ),
          providers: [
            RepositoryProvider<WalletRepository>(
              create: (_) {
                // Make sure the 'locked' overlay is not shown after navigating to LoginDetailScreen.
                final mockRepo = MockWalletRepository();
                when(mockRepo.isLockedStream).thenAnswer((_) => Stream.value(false));
                return mockRepo;
              },
            ),
            RepositoryProvider<PinBloc>(create: (_) => MockPinBloc()),
            RepositoryProvider<IsWalletInitializedUseCase>(create: (_) => MockIsWalletInitializedUseCase()),
            RepositoryProvider<UnlockWalletWithPinUseCase>(create: (_) => MockUnlockWalletWithPinUseCase()),
            RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (c) => MockIsBiometricLoginEnabledUseCase()),
            RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
          ],
        );
      },
    );

    testWidgets(
      'should show OrganizationApprovePage with Login copy for the OrganizationForLogin state',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureCheckOrganizationForLogin(
              relyingParty: WalletMockData.organization,
              sessionType: DisclosureSessionType.crossDevice,
              cardRequests: [],
              sharedDataWithOrganizationBefore: false,
            ),
          ),
        );

        final l10n = await TestUtils.englishLocalizations;

        expect(find.byType(OrganizationApprovePage), findsOneWidget);
        final loginTitle = l10n.organizationApprovePageLoginTitle(WalletMockData.organization.displayName);
        expect(find.text(loginTitle), findsOneWidget);
      },
    );

    testWidgets(
      'should navigate to LoginDetailScreen when show details is pressed for OrganizationForLogin',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureCheckOrganizationForLogin(
              relyingParty: WalletMockData.organization,
              sessionType: DisclosureSessionType.crossDevice,
              cardRequests: [],
              sharedDataWithOrganizationBefore: false,
            ),
          ),
          providers: [
            RepositoryProvider<WalletRepository>(
              create: (_) {
                // Make sure the 'locked' overlay is not shown after navigating to LoginDetailScreen.
                final mockRepo = MockWalletRepository();
                when(mockRepo.isLockedStream).thenAnswer((_) => Stream.value(false));
                return mockRepo;
              },
            ),
            RepositoryProvider<PinBloc>(create: (_) => MockPinBloc()),
            RepositoryProvider<IsWalletInitializedUseCase>(create: (_) => MockIsWalletInitializedUseCase()),
            RepositoryProvider<UnlockWalletWithPinUseCase>(create: (_) => MockUnlockWalletWithPinUseCase()),
            RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (c) => MockIsBiometricLoginEnabledUseCase()),
            RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
          ],
        );

        final l10n = await TestUtils.englishLocalizations;
        await tester.tap(find.text(l10n.organizationApprovePageMoreInfoLoginCta));
        await tester.pumpAndSettle();

        expect(find.byType(LoginDetailScreen), findsOneWidget);
        expect(find.textContaining(WalletMockData.organization.displayName), findsWidgets);
        expect(find.text(l10n.privacySectionTitle), findsOneWidget);
        expect(find.text(l10n.privacySectionCta), findsOneWidget);
      },
    );

    testWidgets(
      'should display the missing attributes in the details sheet for DisclosureMissingAttributes',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureMissingAttributes(
              relyingParty: WalletMockData.organization,
              missingAttributes: [
                MissingAttribute.untranslated(key: 'text_key', label: 'Label'),
                MissingAttribute.untranslated(key: 'text_key', label: 'Label'),
              ],
              isCrossDevice: false,
            ),
          ),
        );

        // Tap show details button to open details sheet
        final l10n = await TestUtils.englishLocalizations;
        await tester.tap(find.text(l10n.missingAttributesPageShowDetailsCta));
        await tester.pumpAndSettle();

        expect(find.byType(MissingAttributesPage), findsOneWidget);
        expect(find.text(WalletMockData.textDataAttribute.label.testValue), findsNWidgets(2));
      },
    );

    testWidgets(
      'should display the attributes for DisclosureConfirmDataAttributes',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureConfirmDataAttributes(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'test purpose'.untranslated,
              cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
              sessionType: DisclosureSessionType.crossDevice,
            ),
          ),
        );

        expect(find.byType(DisclosureConfirmDataAttributesPage), findsOneWidget);
        for (final attribute in WalletMockData.card.attributes) {
          expect(find.text(attribute.label.testValue), findsOneWidget);
        }
        expect(find.text('test purpose'), findsOneWidget);
      },
    );

    testWidgets(
      'should show the PinKeyboard for DisclosureConfirmPin',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureConfirmPin(
              relyingParty: WalletMockData.organization,
              isCrossDevice: false,
              selectedIndices: [0],
            ),
          ),
          providers: [RepositoryProvider<DisclosureRepository>(create: (_) => MockDisclosureRepository())],
        );

        expect(find.byType(DisclosureConfirmPinPage), findsOneWidget);
        expect(find.byType(PinKeyboard), findsOneWidget);
      },
    );

    testWidgets(
      'should show the stopped page for DisclosureStopped',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            MockDisclosureBloc(),
            DisclosureStopped(organization: WalletMockData.organization),
          ),
        );

        expect(find.byType(DisclosureStoppedPage), findsOneWidget);
      },
    );

    testWidgets(
      'should show DisclosureStopSheet when stop is pressed',
      (tester) async {
        final mockDisclosureBloc = MockDisclosureBloc(startDisclosureResult: kSampleReadyToDiscloseResult);
        await tester.pumpWidgetWithAppWrapper(
          const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
            mockDisclosureBloc,
            const DisclosureLoadInProgress(FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps)),
          ),
        );

        await tester.tap(find.byType(CloseIconButton));
        await tester.pumpAndSettle();

        expect(find.byType(DisclosureStopSheet), findsOneWidget);
      },
    );
  });

  group('pin validation', () {
    testWidgets('should prevent navigating back while the disclosure is being accepted', (tester) async {
      final repository = MockDisclosureRepository();
      final completer = Completer<String?>();
      when(repository.acceptDisclosure(any, any)).thenAnswer((_) => completer.future);
      final bloc = MockDisclosureBloc();
      await tester.pumpWidgetWithAppWrapper(
        const DisclosureScreen().withState<DisclosureBloc, DisclosureState>(
          bloc,
          DisclosureConfirmPin(relyingParty: WalletMockData.organization, isCrossDevice: false, selectedIndices: [0]),
        ),
        providers: [RepositoryProvider<DisclosureRepository>.value(value: repository)],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const DisclosureBackPressed(),
        completeValidation: () async => completer.complete(null),
      );
    });
  });
}
