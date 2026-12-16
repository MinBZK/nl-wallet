import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:mocktail/mocktail.dart' as mocktail;
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/data/service/announcement_service.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/pid/commit_issued_pid_usecase.dart';
import 'package:wallet/src/domain/usecase/pid/issue_pid_for_review_usecase.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/common/page/generic_loading_page.dart';
import 'package:wallet/src/feature/common/page/terminal_page.dart';
import 'package:wallet/src/feature/common/widget/loading_indicator.dart';
import 'package:wallet/src/feature/error/error_page.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/wallet/personalize/bloc/wallet_personalize_bloc.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_check_data_offering_page.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_confirm_pin_page.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_confirm_pin_to_retrieve_page.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_intro_page.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_success_page.dart';
import 'package:wallet/src/feature/wallet/personalize/wallet_personalize_screen.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../mocks/wallet_mocks.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/pin_validation_test_utils.dart';
import '../../../test_util/test_utils.dart';
import '../../pin/pin_page_test.dart';

class MockWalletPersonalizeBloc extends MockBloc<WalletPersonalizeEvent, WalletPersonalizeState>
    implements WalletPersonalizeBloc {}

void main() {
  /// All attributes here are needed to satisfy the [PidAttributeMapper] used when rendering the [WalletPersonalizeCheckData] state.
  final sampleMaleAttributes = [
    DataAttribute.untranslated(
      label: 'Voornamen',
      value: const StringValue('John'),
      key: 'mock_firstNames',
    ),
    DataAttribute.untranslated(
      label: 'Achternaam',
      value: const StringValue('Doe'),
      key: 'mock_lastName',
    ),
    DataAttribute.untranslated(
      label: 'Naam bij geboorte',
      value: const StringValue('John'),
      key: 'mock_birthName',
    ),
    DataAttribute.untranslated(
      label: 'Geboortedatum',
      value: const StringValue('01-01-2023'),
      key: 'mock_birthDate',
    ),
    DataAttribute.untranslated(
      label: 'Geboorteplaats',
      value: const StringValue('Amsterdam'),
      key: 'mock_birthPlace',
    ),
    DataAttribute.untranslated(
      label: 'Geboorteland',
      value: const StringValue('Nederland'),
      key: 'mock_birthCountry',
    ),
    DataAttribute.untranslated(
      label: 'Getrouwd of geregistreerd partnerschap',
      value: const StringValue('Nee'),
      key: 'mock_hasSpouseOrPartner',
    ),
    DataAttribute.untranslated(
      label: 'Burger­service­nummer (BSN)',
      value: const StringValue('111222333'),
      key: 'mock_citizenshipNumber',
    ),
    DataAttribute.untranslated(
      label: 'Stad',
      value: const StringValue('Amsterdam'),
      key: 'mock_city',
    ),
    DataAttribute.untranslated(
      label: 'Postcode',
      value: const StringValue('1234AB'),
      key: 'mock_postalCode',
    ),
    DataAttribute.untranslated(
      label: 'Straatnaam',
      value: const StringValue('Dorpsstraat'),
      key: 'mock_streetName',
    ),
    DataAttribute.untranslated(
      label: 'Huisnummer',
      value: const StringValue('1A'),
      key: 'mock_houseNumber',
    ),
  ];

  group('goldens', () {
    testGoldens('ltc1 WalletPersonalizeInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeInitial(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/initial.light');
    });

    testGoldens('ltc1 WalletPersonalizeLoadingIssuanceUrl light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeLoadingIssuanceUrl(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/loading_issuance_url.light');
    });

    testGoldens('ltc1 WalletPersonalizeLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeLoadInProgress(FlowProgress(currentStep: 1, totalSteps: 2)),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/load_in_progress.light');
    });

    testGoldens('ltc1 WalletPersonalizeAddingCards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeAddingCards(FlowProgress(currentStep: 8, totalSteps: 9)),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/adding_cards.light');
    });

    testGoldens('ltc1 WalletPersonalizeAuthenticating light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeAuthenticating(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/authenticating.light');
    });

    testGoldens('ltc1 WalletPersonalizeConnectDigid light', (tester) async {
      const mockUrl = 'https://digid_login';
      bool mockUrlIsOpened = false;

      // Mock the launchUrl plugin and check if the mockUrl comes in
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
        const MethodChannel('plugins.flutter.io/url_launcher'),
        (MethodCall methodCall) async {
          mockUrlIsOpened = methodCall.arguments['url'] == mockUrl;
          return null;
        },
      );

      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeConnectDigid(mockUrl),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );

      await screenMatchesGolden('wallet_personalize/connect_digid.light');

      // Verify that the mockUrl was passed to the url_launcher plugin
      expect(mockUrlIsOpened, isTrue);
    });

    testGoldens(
      'ltc1 WalletPersonalizeAuthenticating - Cancel Dialog - light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
            MockWalletPersonalizeBloc(),
            const WalletPersonalizeAuthenticating(),
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          ],
        );
        final l10n = await TestUtils.englishLocalizations;
        final cancelButtonFinder = find.text(l10n.walletPersonalizeScreenDigidLoadingStopCta);
        await tester.tap(cancelButtonFinder);
        await tester.pumpAndSettle();

        await screenMatchesGolden('wallet_personalize/authenticating.cancel_dialog.light');
      },
    );

    testGoldens('ltc1 WalletPersonalizeConfirmPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen()
            .withState<WalletPersonalizeBloc, WalletPersonalizeState>(
              MockWalletPersonalizeBloc(),
              const WalletPersonalizeConfirmPin([]),
            )
            .withState<PinBloc, PinState>(
              MockPinBloc(),
              const PinEntryInProgress(0),
            ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<CommitIssuedPidUseCase>(
            create: (_) => Mocks.create<CommitIssuedPidUseCase>(),
          ),
        ],
      );
      await screenMatchesGolden('wallet_personalize/confirm_pin.light');
    });

    testGoldens('WalletPersonalizeDigidVerified light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidVerified(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/digid_verified.light');
    });

    testGoldens('WalletPersonalizeDigidVerified dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidVerified(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_personalize/digid_verified.dark.landscape');
    });

    testGoldens('WalletPersonalizeConfirmPinToRetrieve light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeConfirmPinToRetrieve(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<IssuePidForReviewUseCase>(create: (_) => MockIssuePidForReviewUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/confirm_pin_to_retrieve.light');
    });

    testGoldens('ltc1 WalletPersonalizeCheckData light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeCheckData(availableAttributes: sampleMaleAttributes),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/check_data.light');
    });

    testGoldens('ltc1 WalletPersonalizeSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeSuccess(addedCards: [WalletMockData.card, WalletMockData.altCard], userCanTransfer: false),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/success.light');
    });

    testGoldens('ltc1 WalletPersonalizeSuccess dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeSuccess(addedCards: [WalletMockData.card, WalletMockData.altCard], userCanTransfer: false),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('wallet_personalize/success.dark');
    });

    testGoldens('ltc1 WalletPersonalizeDigidFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidFailure(error: GenericError('', sourceError: 'test')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/digid_failure.light');
    });

    testGoldens('ltc1 WalletPersonalizeDigidCancelled light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidCancelled(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/digid_cancelled.light');
    });

    testGoldens('ltc1 WalletPersonalizeDigidFailure Portrait light', (tester) async {
      /// This test verifies that the image scaling is correct when rendered in portrait mode, as the
      /// test above (WalletPersonalizeDigidFailure Light) is treated as landscape.
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidFailure(error: GenericError('', sourceError: 'test')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/digid_failure.portrait.light');
    });

    testGoldens('ltc1 WalletPersonalizeError (GenericError) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(error: GenericError('test', sourceError: 'sourceError')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/generic_error.light');
    });

    testGoldens('ltc1 WalletPersonalizeError (RelyingPartyError) - Relying Party X light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(
            error: RelyingPartyError(sourceError: '', organizationName: 'Relying Party X'),
          ),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/relying_party_error.light');
    });

    testGoldens('ltc1 WalletPersonalizeError (RelyingPartyError) - Unknown relying party dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(error: RelyingPartyError(sourceError: '', organizationName: null)),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_personalize/relying_party_error.party_unknown.dark');
    });
  });

  group('widgets', () {
    testWidgets('should forward continue and confirmed stop on the DigidVerified page to the bloc', (tester) async {
      final mockBloc = MockWalletPersonalizeBloc();
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          mockBloc,
          const WalletPersonalizeDigidVerified(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.walletPersonalizeDigidVerifiedPageContinueCta));
      mocktail.verify(() => mockBloc.add(const WalletPersonalizeContinueToPinPressed())).called(1);

      await tester.tap(find.text(l10n.walletPersonalizeDigidVerifiedPageStopCta));
      await tester.pumpAndSettle();
      mocktail.verifyNever(() => mockBloc.add(const WalletPersonalizeStopPressed()));
      await tester.tap(find.text(l10n.walletPersonalizeScreenExitSheetConfirmCta));
      await tester.pumpAndSettle();
      mocktail.verify(() => mockBloc.add(const WalletPersonalizeStopPressed())).called(1);
    });

    testWidgets('ltc1 should show the continue button on the success page', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeSuccessPageContinueCta), findsOneWidget);
    });

    testWidgets(
      'ltc1 should cancel dialog is dismissed if digid result comes in while it is shown',
      (tester) async {
        // Configure the bloc with a state where the cancel button is visible
        final mockBloc = MockWalletPersonalizeBloc();
        final mockStateStream = BehaviorSubject<WalletPersonalizeState>.seeded(const WalletPersonalizeAuthenticating());
        whenListen(mockBloc, mockStateStream, initialState: mockStateStream.value);

        // Show the loading state (which contains the cancel button)
        await tester.pumpWidgetWithAppWrapper(
          BlocProvider<WalletPersonalizeBloc>(
            create: (c) => mockBloc,
            child: Builder(builder: (context) => const WalletPersonalizeScreen()),
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          ],
        );

        // Find the cancel button and tap it
        final l10n = await TestUtils.englishLocalizations;
        final cancelButtonFinder = find.text(l10n.walletPersonalizeScreenDigidLoadingStopCta);
        await tester.tap(cancelButtonFinder);
        await tester.pumpAndSettle();

        // Verify the cancel dialog is shown
        final stopDialogTitleFinder = find.text(l10n.stopDigidLoginDialogTitle);

        expect(stopDialogTitleFinder, findsOneWidget);

        // Mock digid result coming in
        mockStateStream.add(WalletPersonalizeCheckData(availableAttributes: sampleMaleAttributes));
        await tester.pumpAndSettle();

        // Verify dialog is gone and confirm attributes screen is shown
        expect(stopDialogTitleFinder, findsNothing);
        expect(find.text(l10n.walletPersonalizeCheckDataOfferingPageTitle), findsOneWidget);
      },
    );

    testWidgets(
      'ltc1 should show the no internet error for WalletPersonalizeNetworkError(hasInternet=false)',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
            MockWalletPersonalizeBloc(),
            const WalletPersonalizeError(
              error: NetworkError(hasInternet: false, sourceError: 'test'),
            ),
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          ],
        );

        await tester.pumpAndSettle();

        final l10n = await TestUtils.englishLocalizations;

        // Verify the 'no internet' title is shown
        final noInternetHeadlineFinder = find.text(l10n.errorScreenNoInternetHeadline);

        expect(noInternetHeadlineFinder, findsAtLeastNWidgets(1));

        // Verify the 'try again' cta is shown
        final tryAgainCtaFinder = find.text(l10n.generalRetry);
        expect(tryAgainCtaFinder, findsOneWidget);

        // Verify the 'show details' cta is shown
        final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
        expect(showDetailsCtaFinder, findsOneWidget);
      },
    );

    testWidgets(
      'ltc1 should show the server error for WalletPersonalizeNetworkError(hasInternet=true)',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
            MockWalletPersonalizeBloc(),
            const WalletPersonalizeError(
              error: NetworkError(hasInternet: true, sourceError: 'test'),
            ),
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          ],
        );

        await tester.pumpAndSettle();

        final l10n = await TestUtils.englishLocalizations;

        // Verify the 'server error' title is shown
        final noInternetHeadlineFinder = find.text(l10n.errorScreenServerHeadline);

        expect(noInternetHeadlineFinder, findsAtLeastNWidgets(1));

        // Verify the 'try again' cta is shown
        final tryAgainCtaFinder = find.text(l10n.generalRetry);
        expect(tryAgainCtaFinder, findsOneWidget);

        // Verify the 'show details' cta is shown
        final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
        expect(showDetailsCtaFinder, findsOneWidget);
      },
    );

    testWidgets('ltc1 should show the generic error for the SetupSecurityGenericError state', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(
            error: GenericError('generic', sourceError: 'test'),
          ),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );

      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Verify the 'something went wrong' title is shown
      final headlineFinder = find.text(l10n.errorScreenGenericHeadline);

      expect(headlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'try again' cta is shown
      final tryAgainCtaFinder = find.text(l10n.generalRetry);
      expect(tryAgainCtaFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc1 should show session expired for the WalletPersonalizeSessionExpired state', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(
            error: SessionError(state: SessionState.expired, sourceError: 'test'),
          ),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );

      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Verify the 'session expired' title is shown
      final headlineFinder = find.text(l10n.errorScreenSessionExpiredHeadline);

      expect(headlineFinder, findsAtLeastNWidgets(1));

      // Verify the 'try again' cta is shown
      final tryAgainCtaFinder = find.text(l10n.generalRetry);
      expect(tryAgainCtaFinder, findsOneWidget);

      // Verify the 'show details' cta is shown
      final showDetailsCtaFinder = find.text(l10n.generalShowDetailsCta);
      expect(showDetailsCtaFinder, findsOneWidget);
    });

    testWidgets('ltc1 should show WalletPersonalizeIntroPage for WalletPersonalizeInitial', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeInitial(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(WalletPersonalizeIntroPage), findsOneWidget);
    });

    testWidgets('ltc1 should show GenericLoadingPage for WalletPersonalizeLoadingIssuanceUrl', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeLoadingIssuanceUrl(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(GenericLoadingPage), findsOneWidget);
    });

    testWidgets('ltc1 should show GenericLoadingPage for WalletPersonalizeConnectDigid', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeConnectDigid('auth_url'),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(GenericLoadingPage), findsOneWidget);
    });

    testWidgets('ltc1 should expose the status as a single heading above a loader for WalletPersonalizeConnectDigid', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeConnectDigid('auth_url'),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );

      final l10n = await TestUtils.englishLocalizations;
      final titleFinder = find.text(l10n.walletPersonalizeScreenAwaitingUserAuthTitle);

      expect(titleFinder, findsOneWidget);
      expect(
        tester.getSemantics(titleFinder),
        matchesSemantics(label: l10n.walletPersonalizeScreenAwaitingUserAuthTitle, isHeader: true),
      );
      expect(find.byType(LoadingIndicator), findsOneWidget);
    });

    testWidgets('ltc1 should announce the new status once when DigiD is opened for WalletPersonalizeConnectDigid', (
      tester,
    ) async {
      final announcementService = MockAnnouncementService();
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeLoadingIssuanceUrl(),
          streamStates: [const WalletPersonalizeConnectDigid('auth_url')],
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<AnnouncementService>.value(value: announcementService),
        ],
      );
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      verify(announcementService.announce(l10n.walletPersonalizeScreenAwaitingUserAuthTitle)).called(1);
      verifyNever(announcementService.announce(l10n.walletPersonalizeScreenLoadingDigiDUrlTitle));
    });

    testWidgets('ltc1 should show GenericLoadingPage for WalletPersonalizeAuthenticating', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeAuthenticating(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(GenericLoadingPage), findsOneWidget);
    });

    testWidgets('ltc1 should show GenericLoadingPage for WalletPersonalizeLoadInProgress', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeLoadInProgress(FlowProgress(totalSteps: 5, currentStep: 1)),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(GenericLoadingPage), findsOneWidget);
    });

    testWidgets('ltc1 should show the check data page for WalletPersonalizeCheckData', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeCheckData(availableAttributes: sampleMaleAttributes),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(WalletPersonalizeCheckDataOfferingPage), findsOneWidget);
    });

    testWidgets('ltc1 should show WalletPersonalizeConfirmPinPage for WalletPersonalizeConfirmPin', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeConfirmPin(sampleMaleAttributes),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<PinBloc>(create: (_) => MockPinBloc()),
          RepositoryProvider<CommitIssuedPidUseCase>(create: (_) => MockCommitIssuedPidUseCase()),
        ],
      );
      expect(find.byType(WalletPersonalizeConfirmPinPage), findsOneWidget);
    });

    testWidgets('should show WalletPersonalizeConfirmPinToRetrievePage on WalletPersonalizeConfirmPinToRetrieve', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeConfirmPinToRetrieve(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<IssuePidForReviewUseCase>(create: (_) => MockIssuePidForReviewUseCase()),
        ],
      );

      expect(find.byType(WalletPersonalizeConfirmPinToRetrievePage), findsOneWidget);
      expect(find.byType(WalletPersonalizeConfirmPinPage), findsNothing);
    });

    testWidgets(
      'should dispatch WalletPersonalizePidRetrieved with the attributes on WalletPersonalizeConfirmPinToRetrieve',
      (
        tester,
      ) async {
        final bloc = MockWalletPersonalizeBloc();
        await tester.pumpWidgetWithAppWrapper(
          const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
            bloc,
            const WalletPersonalizeConfirmPinToRetrieve(),
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
            RepositoryProvider<IssuePidForReviewUseCase>(create: (_) => MockIssuePidForReviewUseCase()),
          ],
        );

        final page = tester.widget<WalletPersonalizeConfirmPinToRetrievePage>(
          find.byType(WalletPersonalizeConfirmPinToRetrievePage),
        );
        page.onPidRetrieved(sampleMaleAttributes);

        mocktail.verify(() => bloc.add(WalletPersonalizePidRetrieved(sampleMaleAttributes))).called(1);
      },
    );

    testWidgets('should dispatch WalletPersonalizeAcceptPidFailed on WalletPersonalizeConfirmPinToRetrieve failure', (
      tester,
    ) async {
      final bloc = MockWalletPersonalizeBloc();
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          bloc,
          const WalletPersonalizeConfirmPinToRetrieve(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<IssuePidForReviewUseCase>(create: (_) => MockIssuePidForReviewUseCase()),
        ],
      );

      const error = GenericError('error', sourceError: 'test');
      final page = tester.widget<WalletPersonalizeConfirmPinToRetrievePage>(
        find.byType(WalletPersonalizeConfirmPinToRetrievePage),
      );
      final context = tester.element(find.byType(WalletPersonalizeConfirmPinToRetrievePage));
      page.onRetrievePidFailed(context, const PinValidateError(error: error));

      mocktail.verify(() => bloc.add(const WalletPersonalizeAcceptPidFailed(error: error))).called(1);
    });

    testWidgets('ltc1 should show the success page for WalletPersonalizeSuccess', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          WalletPersonalizeSuccess(addedCards: [WalletMockData.card, WalletMockData.altCard], userCanTransfer: false),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(WalletPersonalizeSuccessPage), findsOneWidget);
    });

    testWidgets(
      'ltc1 should push WalletTransferTargetScreen for WalletPersonalizeSuccess with userCanTransfer = true',
      (
        tester,
      ) async {
        await tester.pumpWidgetWithAppWrapper(
          const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
            MockWalletPersonalizeBloc(),
            const WalletPersonalizeInitial(),
            streamStates: [
              WalletPersonalizeSuccess(
                addedCards: [WalletMockData.card, WalletMockData.altCard],
                userCanTransfer: true,
              ),
            ],
          ),
          providers: [
            RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          ],
        );

        // Verify if navigation occurred by checking for the route name (rendered by our test route navigator)
        expect(find.text(WalletRoutes.walletTransferTargetRoute), findsOneWidget);
      },
    );

    testWidgets('ltc1 should show ErrorPage for WalletPersonalizeError', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(error: GenericError('test', sourceError: 'test')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(ErrorPage), findsOneWidget);
      final l10n = await TestUtils.englishLocalizations;
      expect(find.text(l10n.errorScreenGenericHeadline), findsAtLeast(1));
    });

    testWidgets('ltc1 should show WalletPersonalizeDigidErrorPage for WalletPersonalizeDigidCancelled', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidCancelled(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.byType(TerminalPage), findsOneWidget);
      expect(find.text(l10n.walletPersonalizeDigidCancelledPageTitle), findsOneWidget);
    });

    testWidgets('ltc1 should show WalletPersonalizeDigidErrorPage for WalletPersonalizeDigidFailure', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeDigidFailure(error: GenericError('', sourceError: 'test')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.byType(TerminalPage), findsOneWidget);
      expect(find.text(l10n.walletPersonalizeDigidErrorPageTitle), findsOneWidget);
    });

    testWidgets('ltc1 should show the server related ErrorPage for WalletPersonalizeError (NetworkError)', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(
            error: NetworkError(hasInternet: true, sourceError: 'test'),
          ),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(ErrorPage), findsOneWidget);
    });

    testWidgets('ltc1 should show ErrorPage for WalletPersonalizeGenericError', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(error: GenericError('generic', sourceError: 'test')),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(ErrorPage), findsOneWidget);
    });

    testWidgets('ltc1 should show ErrorPage for WalletPersonalizeSessionExpired', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeError(
            error: SessionError(state: SessionState.expired, sourceError: 'test'),
          ),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      expect(find.byType(ErrorPage), findsOneWidget);
      final l10n = await TestUtils.englishLocalizations;
      expect(find.text(l10n.errorScreenSessionExpiredHeadline), findsAtLeast(1));
    });

    testWidgets('ltc1 should show a dedicated loading message for WalletPersonalizeAddingCards', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          MockWalletPersonalizeBloc(),
          const WalletPersonalizeAddingCards(FlowProgress(currentStep: 8, totalSteps: 9)),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeScreenAddingCardsSubtitle), findsOneWidget);
    });
  });

  group('pin validation', () {
    testWidgets('should prevent navigating back while the pid is being retrieved', (tester) async {
      final useCase = MockIssuePidForReviewUseCase();
      final completer = Completer<Result<List<Attribute>>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockWalletPersonalizeBloc();
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          bloc,
          const WalletPersonalizeConfirmPinToRetrieve(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<IssuePidForReviewUseCase>.value(value: useCase),
        ],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: WalletPersonalizeBackPressed(),
        completeValidation: () async => completer.complete(const Result.success([])),
      );
    });

    testWidgets('should prevent navigating back while the pid is being added', (tester) async {
      provideDummy<Result<TransferState>>(const Result.success(TransferState.unavailable));
      final useCase = MockCommitIssuedPidUseCase();
      final completer = Completer<Result<TransferState>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockWalletPersonalizeBloc();
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeScreen().withState<WalletPersonalizeBloc, WalletPersonalizeState>(
          bloc,
          WalletPersonalizeConfirmPin(sampleMaleAttributes),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<CommitIssuedPidUseCase>.value(value: useCase),
        ],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: WalletPersonalizeBackPressed(),
        completeValidation: () async => completer.complete(const Result.success(TransferState.unavailable)),
      );
    });
  });
}
