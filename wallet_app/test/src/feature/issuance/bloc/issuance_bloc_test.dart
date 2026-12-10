import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/disclosure/disclose_card_request.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_session_type.dart';
import 'package:wallet/src/domain/model/issuance/start_issuance_result.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/issuance/bloc/issuance_bloc.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../mocks/wallet_mock_data.dart';
import '../../../mocks/wallet_mocks.dart';

final _kDefaultReadyToDiscloseResponse = StartIssuanceReadyToDisclose(
  relyingParty: WalletMockData.organization,
  sessionType: DisclosureSessionType.sameDevice,
  cardRequests: [WalletMockData.discloseCardRequestMultiCard],
  requestPurpose: {},
);

void main() {
  final MockStartIssuanceUseCase startIssuanceUseCase = MockStartIssuanceUseCase();
  final MockCancelSessionUseCase cancelSessionUseCase = MockCancelSessionUseCase();
  final MockContinueIssuanceUseCase continueIssuanceUseCase = MockContinueIssuanceUseCase();
  final MockCommitIssuedCardsUseCase commitIssuedCardsUseCase = MockCommitIssuedCardsUseCase();

  setUp(() {
    reset(commitIssuedCardsUseCase);
  });

  IssuanceBloc createBloc({bool isRefreshFlow = false}) => IssuanceBloc(
    startIssuanceUseCase,
    continueIssuanceUseCase,
    cancelSessionUseCase,
    commitIssuedCardsUseCase,
  );

  blocTest(
    'ltc5 should have the initial state',
    build: createBloc,
    verify: (bloc) => expect(bloc.state, const IssuanceInitial()),
  );

  blocTest(
    'ltc5 should emit IssuanceGenericError when issuance can not be initiated',
    setUp: () => when(
      startIssuanceUseCase.invoke(any, type: anyNamed('type')),
    ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
    build: () => createBloc(isRefreshFlow: true),
    act: (bloc) => bloc.add(const IssuanceSessionStarted('https://example.org')),
    expect: () => [
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceError>(),
    ],
  );

  blocTest(
    'ltc5 should complete the happy path - cross device',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(
          StartIssuanceReadyToDisclose(
            relyingParty: WalletMockData.organization,
            sessionType: DisclosureSessionType.crossDevice,
            cardRequests: [],
            requestPurpose: {},
          ),
        ),
      );
      when(commitIssuedCardsUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(IssuancePinForDisclosureConfirmed(cards: [WalletMockData.altCard]));
      await pumpEventQueue();
      bloc.add(const IssuanceRetrievedCardsApproved());
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      IssuanceReviewRetrievedCards(cards: [WalletMockData.altCard]),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceCompleted>().having((it) => it.addedCards, 'added cards should match', [WalletMockData.altCard]),
    ],
    verify: (_) => verify(commitIssuedCardsUseCase.invoke()).called(1),
  );

  blocTest(
    'ltc5 should complete the happy path - same device',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
      when(commitIssuedCardsUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(IssuancePinForDisclosureConfirmed(cards: [WalletMockData.altCard]));
      await pumpEventQueue();
      bloc.add(const IssuanceRetrievedCardsApproved());
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      IssuanceReviewRetrievedCards(cards: [WalletMockData.altCard]),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceCompleted>().having((it) => it.addedCards, 'added cards should match', [WalletMockData.altCard]),
    ],
    verify: (_) => verify(commitIssuedCardsUseCase.invoke()).called(1),
  );

  blocTest(
    'ltc5 should complete the happy path - pre-authorized offer',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(StartIssuanceAuthorized(issuer: WalletMockData.organization)),
      );
      when(commitIssuedCardsUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]));
      await pumpEventQueue();
      bloc.add(const IssuanceRetrievedCardsApproved());
      await pumpEventQueue();
    },
    expect: () => [
      IssuanceConfirmIssuer(organization: WalletMockData.organization),
      IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
      isA<IssuanceLoadInProgress>(),
      IssuanceReviewRetrievedCards(cards: [WalletMockData.card]),
      isA<IssuanceLoadInProgress>(),
      IssuanceCompleted(addedCards: [WalletMockData.card]),
    ],
    verify: (_) => verify(commitIssuedCardsUseCase.invoke()).called(1),
  );

  blocTest(
    'ltc5 should complete the happy path - authorization required',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => const Result.success(
          StartIssuanceAuthorizationRequired('https://example.org/auth'),
        ),
      );
      when(continueIssuanceUseCase.invoke(any)).thenAnswer((_) async => Result.success(WalletMockData.organization));
      when(commitIssuedCardsUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]));
      await pumpEventQueue();
      bloc.add(const IssuanceRetrievedCardsApproved());
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceAuthenticateWithIssuer>().having(
        (it) => it.authUrl,
        'auth url should match',
        'https://example.org/auth',
      ),
      IssuanceConfirmIssuer(organization: WalletMockData.organization),
      IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
      isA<IssuanceLoadInProgress>(),
      IssuanceReviewRetrievedCards(cards: [WalletMockData.card]),
      isA<IssuanceLoadInProgress>(),
      IssuanceCompleted(addedCards: [WalletMockData.card]),
    ],
    verify: (_) => verify(commitIssuedCardsUseCase.invoke()).called(1),
  );

  blocTest(
    'should emit IssuanceNoCardsRetrieved when no cards are retrieved after the pin',
    setUp: () {
      when(continueIssuanceUseCase.invoke(any)).thenAnswer((_) async => Result.success(WalletMockData.organization));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(const IssuancePinToRetrieveCardsConfirmed(cards: []));
      await pumpEventQueue();
    },
    expect: () => [
      IssuanceConfirmIssuer(organization: WalletMockData.organization),
      IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
      isA<IssuanceLoadInProgress>(),
      IssuanceNoCardsRetrieved(organization: WalletMockData.organization),
    ],
  );

  blocTest(
    'should emit an error when storing the retrieved cards fails',
    setUp: () {
      when(continueIssuanceUseCase.invoke(any)).thenAnswer((_) async => Result.success(WalletMockData.organization));
      when(commitIssuedCardsUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('', sourceError: 'test')),
      );
      when(cancelSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]));
      await pumpEventQueue();
      bloc.add(const IssuanceRetrievedCardsApproved());
    },
    expect: () => [isA<IssuanceError>()],
    skip: 5,
  );

  blocTest(
    'should cancel the session when stopping while reviewing the retrieved cards',
    setUp: () {
      when(continueIssuanceUseCase.invoke(any)).thenAnswer((_) async => Result.success(WalletMockData.organization));
      when(cancelSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]));
      await pumpEventQueue();
      bloc.add(const IssuanceStopRequested());
    },
    expect: () => [isA<IssuanceStopped>()],
    verify: (_) => verifyNever(commitIssuedCardsUseCase.invoke()),
    skip: 4,
  );

  blocTest(
    'should return to IssuanceConfirmIssuer when pressing back on the pin',
    setUp: () {
      when(continueIssuanceUseCase.invoke(any)).thenAnswer((_) async => Result.success(WalletMockData.organization));
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(const IssuanceBackPressed());
    },
    expect: () => [
      IssuanceConfirmIssuer(organization: WalletMockData.organization),
      IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
      isA<IssuanceConfirmIssuer>().having((it) => it.didGoBack, 'didGoBack', isTrue),
    ],
  );

  blocTest(
    'ltc5 should handle authorization failed',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => const Result.success(
          StartIssuanceAuthorizationRequired('https://example.org/auth'),
        ),
      );
      when(continueIssuanceUseCase.invoke(any)).thenAnswer(
        (_) async => const Result.error(GenericError('auth failed', sourceError: 'test')),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceSessionContinued('https://example.org/callback'));
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceAuthenticateWithIssuer>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceError>(),
    ],
  );

  blocTest(
    'ltc5 should handle the missing attributes path',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(
          StartIssuanceMissingAttributes(
            relyingParty: WalletMockData.organization,
            sessionType: DisclosureSessionType.crossDevice,
            missingAttributes: [MissingAttribute(label: 'missing'.untranslated)],
          ),
        ),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async => bloc.add(const IssuanceSessionStarted('https://example.org')),
    expect: () => [
      isA<IssuanceMissingAttributes>().having(
        (state) => state.missingAttributes,
        'contains sample missing attribute',
        [MissingAttribute(label: 'missing'.untranslated)],
      ),
    ],
  );

  blocTest(
    'ltc5 should emit IssuanceNoCardsRetrieved when pin disclosure does not result in cards',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      await pumpEventQueue();
      bloc.add(const IssuancePinForDisclosureConfirmed(cards: []));
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceNoCardsRetrieved>(),
    ],
  );

  blocTest(
    'ltc5 should handle back press from confirm pin for disclosure',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(const IssuanceBackPressed());
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceCheckOrganization>(),
    ],
  );

  blocTest(
    'ltc5 should handle the decline sharing attributes to organization path',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      bloc.add(const IssuanceShareRequestedAttributesDeclined());
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceStopped>(),
    ],
  );

  blocTest(
    'ltc5 should handle the disclosure failed with network error path',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(const IssuanceConfirmPinFailed(error: NetworkError(hasInternet: true, sourceError: 'test')));
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceError>().having((it) => it.error, 'Network', isA<NetworkError>()),
    ],
  );

  blocTest(
    'ltc5 should handle the issuance failed with generic error path',
    setUp: () {
      clearInteractions(cancelSessionUseCase);
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(StartIssuanceAuthorized(issuer: WalletMockData.organization)),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceIssuerApproved());
      bloc.add(const IssuanceConfirmPinFailed(error: NetworkError(hasInternet: true, sourceError: 'test')));
    },
    expect: () => [
      isA<IssuanceConfirmIssuer>(),
      isA<IssuanceProvidePinToRetrieveCards>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceError>().having((it) => it.error, 'Network', isA<NetworkError>()),
    ],
    verify: (_) {
      // once during init, network error and the close callback.
      verify(cancelSessionUseCase.invoke()).called(3);
    },
  );

  blocTest(
    'ltc5 should handle a session error when trying to continue issuance',
    setUp: () {
      clearInteractions(cancelSessionUseCase);
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(
        const IssuanceConfirmPinFailed(
          error: SessionError(state: SessionState.expired, sourceError: 'test'),
        ),
      );
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceSessionExpired>(),
    ],
  );

  blocTest(
    'ltc5 should lead to cancelled session state when path where session was cancelled externally',
    setUp: () {
      clearInteractions(cancelSessionUseCase);
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();
      bloc.add(const IssuanceOrganizationApproved());
      bloc.add(
        const IssuanceConfirmPinFailed(
          error: SessionError(state: SessionState.cancelled, sourceError: 'test'),
        ),
      );
      await pumpEventQueue();
    },
    expect: () => [
      isA<IssuanceCheckOrganization>(),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceLoadInProgress>(),
      isA<IssuanceError>().having(
        (it) => (it.error as SessionError).state,
        'Cancellation error',
        SessionState.cancelled,
      ),
    ],
  );

  blocTest(
    'ltc5 should maintain the custom selection when navigating back and forth between check organization and pin input',
    setUp: () {
      when(startIssuanceUseCase.invoke(any, type: anyNamed('type'))).thenAnswer(
        (_) async => Result.success(_kDefaultReadyToDiscloseResponse),
      );
    },
    build: () => createBloc(isRefreshFlow: false),
    act: (bloc) async {
      bloc.add(const IssuanceSessionStarted('https://example.org'));
      await pumpEventQueue();

      // Select a different card
      final cardRequest = _kDefaultReadyToDiscloseResponse.cardRequests.first;
      expect(
        cardRequest.hasAlternatives,
        isTrue,
        reason: 'sanity check to see if provided sample supports card selection',
      );
      final update = cardRequest.select(cardRequest.alternatives.first);
      bloc.add(IssuanceAlternativeCardSelected(update));
      // Navigate to Pin Input
      bloc.add(const IssuanceOrganizationApproved());
      await pumpEventQueue();
      // Navigate back to Check Organization
      bloc.add(const IssuanceBackPressed());
      await pumpEventQueue();
      // Navigate back to Pin Input
      bloc.add(const IssuanceOrganizationApproved());
    },
    expect: () => [
      isA<IssuanceCheckOrganization>().having(
        (it) => it.cardRequests.selectedIndices,
        'verify initial selection',
        [0],
      ),
      isA<IssuanceCheckOrganization>().having(
        (it) => it.cardRequests.selectedIndices,
        'verify altered selection',
        [1],
      ),
      isA<IssuanceProvidePinForDisclosure>(),
      isA<IssuanceCheckOrganization>().having(
        (it) => it.cardRequests.selectedIndices,
        'verify altered selection is maintained',
        [1],
      ),
      isA<IssuanceProvidePinForDisclosure>(),
    ],
  );
}
