import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:mocktail/mocktail.dart' as mocktail;
import 'package:wallet/src/data/repository/issuance/issuance_repository.dart';
import 'package:wallet/src/data/repository/wallet/wallet_repository.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/card/wallet_card.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/organization.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/app/check_is_app_initialized_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/is_biometric_login_enabled_usecase.dart';
import 'package:wallet/src/domain/usecase/issuance/issue_cards_for_review_usecase.dart';
import 'package:wallet/src/domain/usecase/pin/unlock_wallet_with_pin_usecase.dart';
import 'package:wallet/src/feature/common/widget/button/icon/close_icon_button.dart';
import 'package:wallet/src/feature/common/widget/button/icon/help_icon_button.dart';
import 'package:wallet/src/feature/issuance/bloc/issuance_bloc.dart';
import 'package:wallet/src/feature/issuance/issuance_request_details_screen.dart';
import 'package:wallet/src/feature/issuance/issuance_screen.dart';
import 'package:wallet/src/feature/issuance/page/issuance_confirm_issuer_page.dart';
import 'package:wallet/src/feature/issuance/page/issuance_review_cards_page.dart';
import 'package:wallet/src/feature/organization/approve/organization_approve_page.dart';
import 'package:wallet/src/util/extension/string_extension.dart';
import 'package:wallet/src/util/manager/biometric_unlock_manager.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../mocks/wallet_mocks.mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';

class MockIssuanceBloc extends MockBloc<IssuanceEvent, IssuanceState> implements IssuanceBloc {
  @override
  Organization? get relyingParty => WalletMockData.organization;
}

void main() {
  group('goldens', () {
    testGoldens('ltc5 IssuanceInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceInitial(),
        ),
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc5 IssuanceInitial dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceInitial(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('initial.dark.landscape');
    });

    testGoldens('ltc5 IssuanceLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceLoadInProgress(FlowProgress(currentStep: 3, totalSteps: kIssuanceSteps)),
        ),
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc5 IssuanceLoadInProgress dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceLoadInProgress(FlowProgress(currentStep: 4, totalSteps: kIssuanceSteps)),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('loading.dark.landscape');
    });

    testGoldens('ltc5 IssuanceCheckOrganization light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCheckOrganization(
            organization: WalletMockData.organization,
            purpose: 'sample purpose'.untranslated,
            cardRequests: [WalletMockData.discloseCardRequestSingleCard],
          ),
        ),
      );
      await screenMatchesGolden('check_organization.light');
    });

    testGoldens('ltc5 IssuanceCheckOrganization dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCheckOrganization(
            organization: WalletMockData.organization,
            purpose: 'sample purpose'.untranslated,
            cardRequests: [WalletMockData.discloseCardRequestSingleCard],
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('check_organization.dark.landscape');
    });

    testGoldens('IssuanceAuthenticateWithIssuer - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceAuthenticateWithIssuer(authUrl: 'https://example.org'),
        ),
      );
      await screenMatchesGolden('authenticate_with_issuer.light');
    });

    testGoldens('ltc5 IssuanceMissingAttributes light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceMissingAttributes(
            organization: WalletMockData.organization,
            missingAttributes: [MissingAttribute(label: 'BSN'.untranslated)],
          ),
        ),
      );
      await screenMatchesGolden('missing_attributes.light');
    });

    testGoldens('ltc5 IssuanceMissingAttributes dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceMissingAttributes(
            organization: WalletMockData.organization,
            missingAttributes: [MissingAttribute(label: 'BSN'.untranslated)],
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('missing_attributes.dark.landscape');
    });

    testGoldens('ltc5 IssuanceProvidePinForDisclosure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceProvidePinForDisclosure(selectedIndices: [0]),
        ),
        providers: [
          RepositoryProvider<IssuanceRepository>(create: (c) => MockIssuanceRepository()),
        ],
      );
      await screenMatchesGolden('provide_pin.disclosure.light');
    });

    testGoldens('ltc5 IssuanceProvidePinForDisclosure dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceProvidePinForDisclosure(selectedIndices: [0]),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [
          RepositoryProvider<IssuanceRepository>(create: (c) => MockIssuanceRepository()),
        ],
      );
      await screenMatchesGolden('provide_pin.disclosure.dark.landscape');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - Single card light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [WalletMockData.card.copyWith(attestationId: null)],
          ),
        ),
      );
      await screenMatchesGolden('review_card.light');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - Single card - 2x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [WalletMockData.card.copyWith(attestationId: null)],
          ),
        ),
        surfaceSize: const Size(375, 1000 /* tall enough to show the whole card */),
        textScaleSize: 2,
      );
      await screenMatchesGolden('review_card.light.2x');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - New and updated cards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [
              WalletMockData.altCard.copyWith(attestationId: null),
              WalletMockData.card,
            ],
          ),
        ),
      );
      await screenMatchesGolden('review_new_and_updated_cards.light');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - Only updated cards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [
              WalletMockData.card.copyWith(attestationId: '1'),
              WalletMockData.altCard.copyWith(attestationId: '2'),
            ],
          ),
        ),
      );
      await screenMatchesGolden('review_updated_cards.light');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - Only updated cards dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [
              WalletMockData.card.copyWith(attestationId: '1'),
              WalletMockData.altCard.copyWith(attestationId: '2'),
            ],
          ),
        ),
        surfaceSize: iphoneXSizeLandscape,
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('review_updated_cards.dark.landscape');
    });

    testGoldens('ltc5 IssuanceReviewRetrievedCards - Multi card dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(
            cards: [
              WalletMockData.card.copyWith(attestationId: null),
              WalletMockData.altCard.copyWith(attestationId: null),
            ],
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('review_multi_cards.dark.landscape');
    });

    testGoldens('IssuanceConfirmIssuer light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceConfirmIssuer(organization: WalletMockData.organization),
        ),
      );
      await screenMatchesGolden('confirm_issuer.light');
    });

    testGoldens('IssuanceConfirmIssuer dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceConfirmIssuer(organization: WalletMockData.organization),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('confirm_issuer.dark.landscape');
    });

    testGoldens('IssuanceProvidePinToRetrieveCards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
        ),
        providers: [
          RepositoryProvider<IssueCardsForReviewUseCase>(create: (c) => MockIssueCardsForReviewUseCase()),
        ],
      );
      await screenMatchesGolden('provide_pin.retrieve_cards.light');
    });

    testGoldens('IssuanceReviewRetrievedCards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(cards: [WalletMockData.card.copyWith(attestationId: null)]),
        ),
      );
      await screenMatchesGolden('review_retrieved_cards.light');
    });

    testGoldens('ltc5 IssuanceCompleted - Single card light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCompleted(addedCards: [WalletMockData.card]),
        ),
        providers: [
          RepositoryProvider<IssuanceRepository>(create: (c) => MockIssuanceRepository()),
        ],
      );
      await screenMatchesGolden('completed.light');
    });

    testGoldens('ltc5 IssuanceCompleted - Multi card, No returnUrl dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCompleted(
            addedCards: [WalletMockData.card, WalletMockData.altCard],
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('completed.multi_card.dark.landscape');
    });

    testGoldens('ltc5 StopSheet Disclosure - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCheckOrganization(
            organization: WalletMockData.organization,
            purpose: 'sample purpose'.untranslated,
            cardRequests: [WalletMockData.discloseCardRequestSingleCard],
          ),
        ),
      );

      // Press the stop button
      await tester.tap(find.byKey(kOrganizationApproveRejectButton));
      await tester.pumpAndSettle();

      await screenMatchesGolden('stop_sheet.disclosure.light');
    });

    testGoldens('ltc5 StopSheet - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(cards: [WalletMockData.card.copyWith(attestationId: null)]),
        ),
      );

      // Press the stop button
      await tester.tap(find.byKey(kReviewCardsDeclineButtonKey));
      await tester.pumpAndSettle();

      await screenMatchesGolden('stop_sheet.light');
    });

    testGoldens('ltc5 IssuanceStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceStopped(),
        ),
      );
      await screenMatchesGolden('stopped.light');
    });

    testGoldens('ltc5 IssuanceStopped - with return url light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceStopped(returnUrl: 'https://example.org'),
        ),
      );
      await screenMatchesGolden('stopped.return_url.light');
    });

    testGoldens('ltc5 IssuanceStopped dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceStopped(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('stopped.dark.landscape');
    });

    testGoldens('ltc5 IssuanceGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(
            error: GenericError('test', sourceError: CoreGenericError('test')),
          ),
        ),
      );
      await screenMatchesGolden('error.light');
    });

    testGoldens('ltc5 IssuanceGenericError dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(
            error: GenericError('test', sourceError: CoreGenericError('test')),
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('error.dark.landscape');
    });

    testGoldens('ltc5 IssuanceNoCardsRetrieved light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceNoCardsRetrieved(
            organization: WalletMockData.organization,
          ),
        ),
      );
      await screenMatchesGolden('no_cards_retrieved.light');
    });

    testGoldens('ltc5 IssuanceNoCardsRetrieved dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceNoCardsRetrieved(
            organization: WalletMockData.organization,
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('no_cards_retrieved.dark.landscape');
    });

    testGoldens('ltc5 IssuanceExternalScannerError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceExternalScannerError(error: GenericError('test', sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('external_scanner_error.light');
    });

    testGoldens('ltc5 IssuanceExternalScannerError dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceExternalScannerError(error: GenericError('test', sourceError: 'test')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('external_scanner_error.dark.landscape');
    });

    testGoldens('ltc5 IssuanceNetworkError - no internet light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(error: NetworkError(hasInternet: false, sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('network_error.light');
    });

    testGoldens('ltc5 IssuanceNetworkError - internet available dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(error: NetworkError(hasInternet: true, sourceError: 'test')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('network_error.dark.landscape');
    });

    testGoldens('ltc5 IssuanceSessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceSessionExpired(
            error: GenericError('test', sourceError: 'test'),
            isCrossDevice: false,
            canRetry: true,
            returnUrl: 'https://example.org',
          ),
        ),
      );
      await screenMatchesGolden('session_expired.light');
    });

    testGoldens('ltc5 IssuanceSessionExpired dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceSessionExpired(
            error: GenericError('test', sourceError: 'test'),
            isCrossDevice: true,
            canRetry: false,
            returnUrl: 'https://example.org',
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('session_expired.dark.landscape');
    });

    testGoldens('ltc5 IssuanceCancelledSessionError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(
            error: SessionError(state: .cancelled, sourceError: 'test'),
          ),
        ),
      );
      await screenMatchesGolden('cancelled_session_error.light');
    });

    testGoldens('IssuanceRelyingPartyError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(
            error: RelyingPartyError(sourceError: 'test', organizationName: 'XYZ Bank'),
          ),
        ),
      );
      await screenMatchesGolden('relying_party_error.light');
    });

    testGoldens('IssuancePreAuthorizedCodeExpiredError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(error: PreAuthorizedCodeExpiredError(sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('pre_authorized_code_expired_error.light');
    });

    testGoldens('IssuancePreAuthorizedCodeExpiredError dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(error: PreAuthorizedCodeExpiredError(sourceError: 'test')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('pre_authorized_code_expired_error.dark.landscape');
    });

    testGoldens('ltc5 IssuanceCancelledSessionError dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(
            error: SessionError(state: SessionState.cancelled, sourceError: 'test'),
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('cancelled_session_error.dark.landscape');
    });
  });

  group('widgets', () {
    testWidgets('should show a close button instead of a help button for an expired qr code error', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          const IssuanceError(error: PreAuthorizedCodeExpiredError(sourceError: 'test')),
        ),
      );
      expect(find.byType(HelpIconButton), findsNothing);
      expect(find.byType(CloseIconButton), findsOneWidget);
    });

    testWidgets('ltc5 should show the continue cta when issuance is completed', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceCompleted(
            addedCards: [WalletMockData.card, WalletMockData.altCard],
          ),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeSuccessPageContinueCta), findsOneWidget);
    });

    testWidgets(
      'ltc5 should open the request details screen when pressing show details on the check organization page',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
            MockIssuanceBloc(),
            IssuanceCheckOrganization(
              organization: WalletMockData.organization,
              purpose: 'sample purpose'.untranslated,
              cardRequests: [WalletMockData.discloseCardRequestSingleCard],
            ),
          ),
          providers: [
            RepositoryProvider<WalletRepository>(
              create: (_) {
                final mock = MockWalletRepository();
                when(mock.isLockedStream).thenAnswer((_) => Stream.value(false));
                return mock;
              },
            ),
            RepositoryProvider<IsWalletInitializedUseCase>(create: (_) => MockIsWalletInitializedUseCase()),
            RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
            RepositoryProvider<BiometricUnlockManager>(create: (_) => MockBiometricUnlockManager()),
            RepositoryProvider<UnlockWalletWithPinUseCase>(create: (_) => MockUnlockWalletWithPinUseCase()),
          ],
        );

        // Press the show details button
        await tester.tap(find.byKey(kShowDetailsButtonKey));
        await tester.pumpAndSettle();

        expect(find.byType(IssuanceRequestDetailsScreen), findsOneWidget);
      },
    );

    testWidgets('ltc5 should show the stop sheet when the user rejects cards on the review page', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(cards: [WalletMockData.card]),
        ),
      );

      // Press the stop button
      await tester.tap(find.byKey(kReviewCardsDeclineButtonKey));
      await tester.pumpAndSettle();

      // Verify the expected stop sheet description text is shown
      final l10n = await TestUtils.englishLocalizations;
      final organizationName = WalletMockData.card.issuer.displayName;

      expect(find.text(l10n.issuanceStopSheetDescription(organizationName), findRichText: true), findsOneWidget);
    });
    testWidgets('should show the issuer and approve on accept on the confirm issuer page', (tester) async {
      final bloc = MockIssuanceBloc();
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          bloc,
          IssuanceConfirmIssuer(organization: WalletMockData.organization),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      final organizationName = WalletMockData.organization.displayName;

      expect(find.text(l10n.issuanceConfirmIssuerPageTitle(organizationName), findRichText: true), findsAtLeast(1));

      await tester.tap(find.byKey(kConfirmIssuerAcceptButtonKey));
      await tester.pumpAndSettle();

      mocktail.verify(() => bloc.add(const IssuanceIssuerApproved())).called(1);
    });

    testWidgets('should add IssuanceRetrievedCardsApproved when the user accepts on the review retrieved cards page', (
      tester,
    ) async {
      final bloc = MockIssuanceBloc();
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          bloc,
          IssuanceReviewRetrievedCards(cards: [WalletMockData.card.copyWith(attestationId: null)]),
        ),
      );

      await tester.tap(find.byKey(kReviewCardsAcceptButtonKey));
      await tester.pumpAndSettle();

      mocktail.verify(() => bloc.add(const IssuanceRetrievedCardsApproved())).called(1);
    });

    testWidgets('should show the stop sheet when the user declines on the review retrieved cards page', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceReviewRetrievedCards(cards: [WalletMockData.card.copyWith(attestationId: null)]),
        ),
      );

      await tester.tap(find.byKey(kReviewCardsDeclineButtonKey));
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;
      final organizationName = WalletMockData.organization.displayName;

      expect(find.text(l10n.issuanceStopSheetDescription(organizationName), findRichText: true), findsOneWidget);
    });

    testWidgets('should show the stop sheet when the user declines on the confirm issuer page', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          MockIssuanceBloc(),
          IssuanceConfirmIssuer(organization: WalletMockData.organization),
        ),
      );

      await tester.tap(find.byKey(kConfirmIssuerDeclineButtonKey));
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;
      final organizationName = WalletMockData.organization.displayName;

      expect(find.text(l10n.issuanceStopSheetDescription(organizationName), findRichText: true), findsOneWidget);
    });
  });

  group('pin validation', () {
    testWidgets('should prevent navigating back while the attributes are being disclosed', (tester) async {
      final repository = MockIssuanceRepository();
      final completer = Completer<List<WalletCard>>();
      when(repository.discloseForIssuance(any, any)).thenAnswer((_) => completer.future);
      final bloc = MockIssuanceBloc();
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          bloc,
          const IssuanceProvidePinForDisclosure(selectedIndices: [0]),
        ),
        providers: [RepositoryProvider<IssuanceRepository>.value(value: repository)],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const IssuanceBackPressed(),
        completeValidation: () async => completer.complete([]),
      );
    });

    testWidgets('should prevent navigating back while the cards are being retrieved', (tester) async {
      final useCase = MockIssueCardsForReviewUseCase();
      final completer = Completer<Result<List<WalletCard>>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockIssuanceBloc();
      await tester.pumpWidgetWithAppWrapper(
        const IssuanceScreen().withState<IssuanceBloc, IssuanceState>(
          bloc,
          IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
        ),
        providers: [RepositoryProvider<IssueCardsForReviewUseCase>.value(value: useCase)],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const IssuanceBackPressed(),
        completeValidation: () async => completer.complete(const Result.success([])),
      );
    });
  });
}
