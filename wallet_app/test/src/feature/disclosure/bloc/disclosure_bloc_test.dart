import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/src/data/repository/disclosure/disclosure_repository.dart';
import 'package:wallet/src/domain/model/close_proximity/ble_connection_event.dart';
import 'package:wallet/src/domain/model/disclosure/disclose_card_request.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_session_type.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_type.dart';
import 'package:wallet/src/domain/model/disclosure/start_disclosure_request.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/disclosure/bloc/disclosure_bloc.dart';
import 'package:wallet/src/feature/report_issue/reporting_option.dart';
import 'package:wallet/src/util/extension/core_error_extension.dart';
import 'package:wallet/src/util/extension/string_extension.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart' hide SessionType;

import '../../../mocks/wallet_mock_data.dart';
import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockStartDisclosureUseCase startDisclosureUseCase;
  late MockCancelSessionUseCase cancelActiveSessionUseCase;
  late MockGetMostRecentWalletEventUseCase getMostRecentWalletEventUseCase;
  late MockObserveCloseProximityConnectionUseCase observeCloseProximityConnectionUseCase;

  /// Create a new [DisclosureBloc] configured with the (mocked) usecases
  DisclosureBloc create() => DisclosureBloc(
    startDisclosureUseCase,
    cancelActiveSessionUseCase,
    getMostRecentWalletEventUseCase,
    observeCloseProximityConnectionUseCase,
  );

  setUp(() {
    startDisclosureUseCase = MockStartDisclosureUseCase();
    cancelActiveSessionUseCase = MockCancelSessionUseCase();
    getMostRecentWalletEventUseCase = MockGetMostRecentWalletEventUseCase();
    observeCloseProximityConnectionUseCase = MockObserveCloseProximityConnectionUseCase();
    when(observeCloseProximityConnectionUseCase.invoke()).thenAnswer((_) => const Stream.empty());
  });

  test('should have the correct initial state', () {
    expect(create().state, const DisclosureInitial());
  });

  group('Start Disclosure', () {
    group('Same device', () {
      blocTest(
        'should emit DisclosureConfirmDataAttributes when startDisclosure returns StartDisclosureReadyToDisclose for regular disclosure',
        setUp: () {
          when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
            return Result.success(emptyRequest(sessionType: .sameDevice, type: .regular));
          });
        },
        build: create,
        act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
        expect: () => [isA<DisclosureConfirmDataAttributes>()],
      );

      blocTest(
        'should emit DisclosureCheckOrganizationForLogin when startDisclosure returns StartDisclosureReadyToDisclose for login type disclosure',
        setUp: () {
          when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
            return Result.success(emptyRequest(sessionType: .sameDevice, type: .login));
          });
        },
        build: create,
        act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
        expect: () => [isA<DisclosureCheckOrganizationForLogin>()],
      );
    });

    group('Cross device', () {
      blocTest(
        'should emit DisclosureCheckUrl when startDisclosure returns StartDisclosureReadyToDisclose for regular disclosure',
        setUp: () {
          when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
            return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
          });
        },
        build: create,
        act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan(''))),
        expect: () => [isA<DisclosureCheckUrl>()],
      );

      blocTest(
        'should emit DisclosureCheckUrl when startDisclosure returns StartDisclosureReadyToDisclose for login type disclosure',
        setUp: () {
          when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
            return Result.success(emptyRequest(sessionType: .crossDevice, type: .login));
          });
        },
        build: create,
        act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan(''))),
        expect: () => [isA<DisclosureCheckUrl>()],
      );
    });

    blocTest(
      'should emit DisclosureMissingAttributes when startDisclosure returns StartDisclosureMissingAttributes',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(missingAttributesRequest(sessionType: .crossDevice));
        });
      },
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [isA<DisclosureMissingAttributes>()],
    );

    blocTest(
      'should call startDisclosure with isQrCode set to true',
      setUp: () => when(
        startDisclosureUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('http://true'))),
      verify: (_) =>
          verify(startDisclosureUseCase.invoke(const StartDisclosureRequest.qrScan('http://true'))).called(1),
    );

    blocTest(
      'should call startDisclosure with isQrCode set to false',
      setUp: () => when(
        startDisclosureUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('http://false'))),
      verify: (_) =>
          verify(startDisclosureUseCase.invoke(const StartDisclosureRequest.deeplink('http://false'))).called(1),
    );
  });

  group('Navigation & Flow', () {
    blocTest(
      'should emit DisclosureConfirmDataAttributes when the user continues regular disclosure after checking the organization based on StartDisclosureReadyToDisclose',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
      },
      expect: () => [isA<DisclosureCheckUrl>(), isA<DisclosureConfirmDataAttributes>()],
    );

    blocTest(
      'should emit DisclosureConfirmPin when the user continues login type disclosure after checking the organization based on StartDisclosureReadyToDisclose',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .sameDevice, type: .login));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
      },
      expect: () => [
        isA<DisclosureCheckOrganizationForLogin>(),
        isA<DisclosureConfirmPin>(),
      ],
    );

    blocTest(
      'should emit DisclosureConfirmPin when the user opts to share the requested attributes',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        bloc.add(const DisclosureShareRequestedCardsApproved());
      },
      expect: () => [isA<DisclosureConfirmPin>()],
      skip: 2,
    );

    blocTest(
      'should emit DisclosureSuccess (regular) when the user confirms the pin',
      setUp: () {
        when(getMostRecentWalletEventUseCase.invoke()).thenAnswer((_) async => WalletMockData.disclosureEvent);
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosurePinConfirmed());
      },
      expect: () => [
        isA<DisclosureSuccess>().having(
          (it) => it.style,
          'regular type success',
          SuccessStyle.regular,
        ),
      ],
      skip: 3,
    );

    blocTest(
      'should emit DisclosureSuccess (login) when the user confirms the pin',
      setUp: () {
        when(getMostRecentWalletEventUseCase.invoke()).thenAnswer((_) async => WalletMockData.disclosureEvent);
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .sameDevice, type: .login));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosurePinConfirmed(returnUrl: 'https://example.org'));
      },
      expect: () => [
        isA<DisclosureSuccess>().having((it) => it.style, 'login type success', SuccessStyle.login),
      ],
      skip: 2,
    );

    blocTest(
      'should emit DisclosureSuccess (same device - no return url) when the user confirms the pin for same device without a return url',
      setUp: () {
        when(getMostRecentWalletEventUseCase.invoke()).thenAnswer((_) async => WalletMockData.disclosureEvent);
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .sameDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosurePinConfirmed(returnUrl: null));
      },
      expect: () => [
        isA<DisclosureSuccess>().having(
          (it) => it.style,
          'same_device_no_return_url type success',
          SuccessStyle.sameDeviceNoReturnUrl,
        ),
      ],
      skip: 2,
    );

    blocTest(
      'should emit DisclosureSuccess (close_proximity) when the user confirms the pin',
      setUp: () {
        when(getMostRecentWalletEventUseCase.invoke()).thenAnswer((_) async => WalletMockData.disclosureEvent);
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .closeProximity, type: .login));
        });
        when(observeCloseProximityConnectionUseCase.invoke()).thenAnswer((_) => const Stream.empty());
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.closeProximity()));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosurePinConfirmed());
      },
      expect: () => [
        isA<DisclosureCheckOrganizationForLogin>(),
        isA<DisclosureConfirmPin>(),
        isA<DisclosureSuccess>().having(
          (it) => it.style,
          'close proximity type success',
          SuccessStyle.closeProximity,
        ),
      ],
    );

    blocTest(
      'should emit DisclosureCheckUrl when user presses back from the DisclosureConfirmDataAttributes state',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        bloc.add(const DisclosureBackPressed());
      },
      expect: () => [
        isA<DisclosureCheckUrl>(),
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureCheckUrl>().having(
          (it) => it.afterBackPressed,
          'backPressed flag should be true after navigating back',
          isTrue,
        ),
      ],
    );

    blocTest(
      'should emit DisclosureConfirmDataAttributes when user presses back from the DisclosureConfirmPin state',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosureBackPressed());
      },
      expect: () => [
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureConfirmPin>(),
        isA<DisclosureConfirmDataAttributes>().having(
          (it) => it.afterBackPressed,
          'backPressed flag should be true after navigating back',
          isTrue,
        ),
      ],
      skip: 1,
    );

    blocTest(
      'should emit DisclosureCheckOrganizationForLogin when user presses back from the DisclosureConfirmPin state for login type disclosure',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .sameDevice, type: .login));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosureBackPressed());
      },
      expect: () => [
        isA<DisclosureCheckOrganizationForLogin>(),
        isA<DisclosureConfirmPin>(),
        isA<DisclosureCheckOrganizationForLogin>().having(
          (it) => it.afterBackPressed,
          'backPressed flag should be true after navigating back',
          isTrue,
        ),
      ],
    );
  });

  group('Card Selection', () {
    blocTest(
      'should maintain the card selection state when navigating back and forth between CheckUrl and ConfirmDataAttributes',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(
            StartDisclosureReadyToDisclose(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'testPurpose'.untranslated,
              sessionType: DisclosureSessionType.crossDevice,
              type: DisclosureType.regular,
              sharedDataWithOrganizationBefore: false,
              cardRequests: [
                WalletMockData.discloseCardRequestSingleCard,
                WalletMockData.discloseCardRequestMultiCard,
              ],
            ),
          );
        });
      },
      build: create,
      act: (bloc) async {
        // 1. Start session → CheckUrl
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        await pumpEventQueue();

        // 2. Approve URL → ConfirmDataAttributes (initial state with default selection)
        bloc.add(const DisclosureUrlApproved());
        await pumpEventQueue();

        // 3. Update selection of "disclosureCardRequestMultiCard"
        expect(
          WalletMockData.discloseCardRequestMultiCard.hasAlternatives,
          isTrue,
          reason: 'Sanity check to verify we are working with compatible request',
        );
        bloc.add(
          DisclosureAlternativeCardSelected(
            WalletMockData.discloseCardRequestMultiCard.select(
              WalletMockData.discloseCardRequestMultiCard.alternatives.first,
            ),
          ),
        );
        await pumpEventQueue();

        // 4. Press back → CheckUrl
        bloc.add(const DisclosureBackPressed());
        await pumpEventQueue();

        // 5. Approve URL again → ConfirmDataAttributes (should preserve selection)
        bloc.add(const DisclosureUrlApproved());
      },
      expect: () {
        return [
          isA<DisclosureCheckUrl>(),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'initial selection is all 0',
            [0, 0],
          ),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'update selection of second request',
            [0, 1],
          ),
          isA<DisclosureCheckUrl>(),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'updated selection should be maintained',
            [0, 1],
          ),
        ];
      },
    );

    blocTest(
      'should maintain the card selection state when navigating back from ConfirmPin to ConfirmDataAttributes',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(
            StartDisclosureReadyToDisclose(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'testPurpose'.untranslated,
              sessionType: DisclosureSessionType.crossDevice,
              type: DisclosureType.regular,
              sharedDataWithOrganizationBefore: false,
              cardRequests: [
                WalletMockData.discloseCardRequestSingleCard,
                WalletMockData.discloseCardRequestMultiCard,
              ],
            ),
          );
        });
      },
      build: create,
      act: (bloc) async {
        // 1. Start session → CheckUrl
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();

        // 2. Approve URL → ConfirmDataAttributes (initial state with default selection)
        bloc.add(const DisclosureUrlApproved());
        await pumpEventQueue();

        // 3. Update selection of "disclosureCardRequestMultiCard"
        expect(
          WalletMockData.discloseCardRequestMultiCard.hasAlternatives,
          isTrue,
          reason: 'Sanity check to verify we are working with compatible request',
        );
        bloc.add(
          DisclosureAlternativeCardSelected(
            WalletMockData.discloseCardRequestMultiCard.select(
              WalletMockData.discloseCardRequestMultiCard.alternatives.first,
            ),
          ),
        );
        await pumpEventQueue();

        // 4. Proceed to ConfirmPin
        bloc.add(const DisclosureShareRequestedCardsApproved());
        await pumpEventQueue();

        // 5. Press back → ConfirmDataAttributes
        bloc.add(const DisclosureBackPressed());
        await pumpEventQueue();
      },
      expect: () {
        return [
          isA<DisclosureCheckUrl>(),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'initial selection is all 0',
            [0, 0],
          ),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'update selection of second request',
            [0, 1],
          ),
          isA<DisclosureConfirmPin>(),
          isA<DisclosureConfirmDataAttributes>().having(
            (state) => state.cardRequests.selectedIndices,
            'updated selection should be maintained after returning from ConfirmPin',
            [0, 1],
          ),
        ];
      },
    );
  });

  group('Stopping & Cancelling', () {
    blocTest(
      'should emit DisclosureStopped and cancels disclosure when the user stops disclosure while checking the organization for ready to disclose',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureStopRequested());
      },
      expect: () => [isA<DisclosureCheckUrl>(), isA<DisclosureLoadInProgress>(), isA<DisclosureStopped>()],
      verify: (bloc) => verify(cancelActiveSessionUseCase.invoke()).called(greaterThan(0)),
    );

    blocTest(
      'should cancel the active session when the BLoC receives a DisclosureCancelRequested event',
      build: create,
      act: (bloc) => bloc.add(const DisclosureCancelRequested()),
      verify: (bloc) => verify(cancelActiveSessionUseCase.invoke()).called(1),
    );

    blocTest(
      'should emit DisclosureStopped and cancels disclosure when the user stops disclosure while checking the organization for missing attributes',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(missingAttributesRequest(sessionType: .crossDevice));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureStopRequested());
      },
      expect: () => [
        isA<DisclosureMissingAttributes>(),
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureStopped>(),
      ],
      verify: (bloc) => verify(cancelActiveSessionUseCase.invoke()).called(greaterThan(0)),
    );

    blocTest(
      'should emit DisclosureLeftFeedback and disclosure is cancelled when the user leaves feedback when stopping',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.qrScan('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureReportPressed(option: ReportingOption.impersonatingOrganization));
      },
      expect: () => [
        isA<DisclosureCheckUrl>(),
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureLeftFeedback>(),
      ],
      verify: (bloc) => verify(cancelActiveSessionUseCase.invoke()).called(greaterThan(0)),
    );

    blocTest(
      'should make the returnUrl available inside the stopped state when disclosure is stopped and a returnUrl is provided',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .sameDevice, type: .login));
        });
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success('http://example.org'));
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();
        bloc.add(const DisclosureStopRequested());
      },
      expect: () => [
        isA<DisclosureCheckOrganizationForLogin>(),
        isA<DisclosureLoadInProgress>(),
        DisclosureStopped(
          organization: WalletMockData.organization,
          isLoginFlow: true,
          returnUrl: 'http://example.org',
        ),
      ],
    );
  });

  group('Error Handling', () {
    blocTest(
      'should emit generic error when startDisclosure fails',
      setUp: () => when(
        startDisclosureUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureError>(),
      ],
    );

    blocTest(
      'should emit DisclosureNetworkError(hasInternet: true) when startDisclosure fails with network issue',
      setUp: () => when(
        startDisclosureUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: true, sourceError: 'test'))),
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      verify: (bloc) {
        expect(bloc.state, isA<DisclosureError>());
        expect((bloc.state as DisclosureError).error, isA<NetworkError>());
        expect((((bloc.state as DisclosureError).error) as NetworkError).hasInternet, isTrue);
      },
    );

    blocTest(
      'should emit DisclosureNetworkError(hasInternet: false) when startDisclosure fails with network issue and there is no internet',
      setUp: () {
        when(
          startDisclosureUseCase.invoke(any),
        ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: false, sourceError: 'test')));
        when(CoreErrorExtension.networkRepository.hasInternet()).thenAnswer((realInvocation) async {
          await pumpEventQueue();
          return false;
        });
      },
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      verify: (bloc) {
        expect(bloc.state, isA<DisclosureError>());
        expect((bloc.state as DisclosureError).error, isA<NetworkError>());
        expect((((bloc.state as DisclosureError).error) as NetworkError).hasInternet, isFalse);
      },
    );

    blocTest(
      'should emit DisclosureNetworkError when a network error occurs while the user confirms the pin',
      setUp: () {
        when(CoreErrorExtension.networkRepository.hasInternet()).thenAnswer((realInvocation) async {
          await pumpEventQueue();
          return false;
        });
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .crossDevice, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        // Give the bloc 25ms to process the previous event
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        bloc.add(const DisclosureShareRequestedCardsApproved());
        bloc.add(const DisclosureConfirmPinFailed(error: NetworkError(hasInternet: false, sourceError: 'test')));
      },
      expect: () => [isA<DisclosureError>().having((it) => it.error, 'Network error', isA<NetworkError>())],
      skip: 4,
    );

    blocTest(
      'should emit the DisclosureExternalScannerError when a CoreDisclosureSourceMismatchError(isCrossDevice=true) is thrown',
      setUp: () => when(startDisclosureUseCase.invoke(any)).thenAnswer(
        (_) async => const Result.error(
          ExternalScannerError(
            sourceError: CoreDisclosureSourceMismatchError('description', isCrossDevice: true),
          ),
        ),
      ),
      build: create,
      act: (bloc) async => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureExternalScannerError>(),
      ],
    );

    blocTest(
      'should emit DisclosureSessionExpired when a CoreExpiredSessionError is thrown when starting disclosure',
      setUp: () => when(startDisclosureUseCase.invoke(any)).thenAnswer(
        (_) async => const Result.error(
          SessionError(state: SessionState.expired, canRetry: true, sourceError: 'test'),
        ),
      ),
      build: create,
      act: (bloc) async => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureSessionExpired>()
            .having((error) => error.canRetry, 'canRetry', true)
            .having((error) => error.isCrossDevice, 'isCrossDevice', false),
      ],
    );

    blocTest(
      'should emit DisclosureSessionExpired when a CoreExpiredSessionError is thrown when accepting disclosure',
      setUp: () => when(startDisclosureUseCase.invoke(any)).thenAnswer(
        (_) async => Result.success(emptyRequest(sessionType: .crossDevice, type: .regular)),
      ),
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        await pumpEventQueue();
        bloc.add(
          const DisclosureConfirmPinFailed(
            error: SessionError(
              state: SessionState.expired,
              canRetry: false,
              crossDevice: SessionType.sameDevice,
              sourceError: 'test',
            ),
          ),
        );
      },
      expect: () => [
        isA<DisclosureCheckUrl>(),
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureLoadInProgress>(),
        const DisclosureSessionExpired(
          canRetry: false,
          isCrossDevice: true,
          error: SessionError(
            state: SessionState.expired,
            canRetry: false,
            crossDevice: SessionType.sameDevice,
            sourceError: 'test',
          ),
        ),
      ],
    );

    blocTest(
      'should emit a GenericError that contains this returnUrl when a CoreGenericError with a returnUrl is thrown',
      setUp: () {
        return when(startDisclosureUseCase.invoke(any)).thenAnswer(
          (_) async => const Result.error(
            GenericError('', redirectUrl: 'https://example.org', sourceError: 'test'),
          ),
        );
      },
      build: create,
      act: (bloc) async => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureError>().having(
          (error) => error.returnUrl,
          'return url matches that of the error',
          'https://example.org',
        ),
      ],
    );

    blocTest(
      'should emit DisclosureCancelledSessionError when a CoreSessionCancelledError is thrown when accepting disclosure',
      setUp: () => when(startDisclosureUseCase.invoke(any)).thenAnswer(
        (_) async => Result.success(emptyRequest(sessionType: .crossDevice, type: .regular)),
      ),
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();
        bloc.add(const DisclosureUrlApproved());
        await pumpEventQueue();
        bloc.add(
          const DisclosureConfirmPinFailed(
            error: SessionError(
              state: SessionState.cancelled,
              crossDevice: SessionType.crossDevice,
              sourceError: 'test',
            ),
          ),
        );
      },
      expect: () => [
        isA<DisclosureCheckUrl>(),
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureError>().having(
          (it) => it.error,
          'Has correct SessionError',
          equals(
            const SessionError(
              state: SessionState.cancelled,
              crossDevice: SessionType.crossDevice,
              sourceError: 'test',
            ),
          ),
        ),
      ],
    );

    blocTest(
      'should emit DisclosureRelyingPartyError when a RelyingPartyError is thrown',
      setUp: () => when(startDisclosureUseCase.invoke(any)).thenAnswer(
        (_) async => const Result.error(
          RelyingPartyError(
            organizationName: 'organizationName',
            sourceError: 'test',
          ),
        ),
      ),
      build: create,
      act: (bloc) async => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureError>().having((it) => it.error, 'RP Error', isA<RelyingPartyError>()),
      ],
    );
  });

  group('Close Proximity', () {
    late StreamController<BleConnectionEvent> bleEventController;

    setUp(() {
      bleEventController = StreamController<BleConnectionEvent>.broadcast();
      when(observeCloseProximityConnectionUseCase.invoke()).thenAnswer((_) => bleEventController.stream);
    });

    tearDown(() {
      bleEventController.close();
    });

    blocTest(
      'should observe ble events and emit DisclosureConfirmDataAttributes when the session started with closeProximity',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(
            StartDisclosureReadyToDisclose(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'requestPurpose'.untranslated,
              sessionType: DisclosureSessionType.closeProximity,
              type: DisclosureType.regular,
              cardRequests: [],
              sharedDataWithOrganizationBefore: false,
            ),
          );
        });
      },
      build: create,
      act: (bloc) => bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink(''))),
      expect: () => [isA<DisclosureConfirmDataAttributes>()],
      verify: (bloc) => verify(observeCloseProximityConnectionUseCase.invoke()).called(1),
    );

    blocTest(
      'should emit DisclosureCloseProximityDisconnected when ble disconnected',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(
            StartDisclosureReadyToDisclose(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'requestPurpose'.untranslated,
              sessionType: DisclosureSessionType.closeProximity,
              type: DisclosureType.regular,
              cardRequests: [],
              sharedDataWithOrganizationBefore: false,
            ),
          );
        });
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(''));
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();
        bleEventController.add(const BleDisconnected());
      },
      expect: () => [
        isA<DisclosureConfirmDataAttributes>(),
        const DisclosureCloseProximityDisconnected(isLoginFlow: false),
      ],
      verify: (bloc) => verify(cancelActiveSessionUseCase.invoke()).called(1),
    );

    blocTest(
      'should handle a ble error as application error',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(
            StartDisclosureReadyToDisclose(
              relyingParty: WalletMockData.organization,
              requestPurpose: 'requestPurpose'.untranslated,
              sessionType: DisclosureSessionType.closeProximity,
              type: DisclosureType.regular,
              cardRequests: [],
              sharedDataWithOrganizationBefore: false,
            ),
          );
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.deeplink('')));
        await pumpEventQueue();
        bleEventController.add(const BleError(CoreGenericError('test')));
      },
      expect: () => [
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureLoadInProgress>(),
        isA<DisclosureError>(),
      ],
    );

    blocTest(
      'should emit DisclosureCloseProximityDisconnected when close proximity disconnected error occurs',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .closeProximity, type: .regular));
        });
      },
      build: create,
      act: (bloc) async {
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.closeProximity()));
        await pumpEventQueue();
        bloc.add(const DisclosureShareRequestedCardsApproved());
        await pumpEventQueue();
        bloc.add(
          const DisclosureConfirmPinFailed(
            error: CloseProximityDisconnectedError(
              sourceError: CoreCloseProximityDisconnectedError('disconnected'),
            ),
          ),
        );
      },
      expect: () => [
        isA<DisclosureConfirmDataAttributes>(),
        isA<DisclosureConfirmPin>(),
        const DisclosureCloseProximityDisconnected(isLoginFlow: false),
      ],
      verify: (bloc) => verifyNever(cancelActiveSessionUseCase.invoke()),
    );

    blocTest(
      'should ignore proximity events when state is DisclosureSuccess',
      build: create,
      seed: () => DisclosureSuccess(relyingParty: WalletMockData.organization, isCrossDevice: false),
      act: (bloc) => bloc.add(const DisclosureCloseProximityEventReceived(BleDisconnected())),
      expect: () => [],
      verify: (bloc) => verifyNever(cancelActiveSessionUseCase.invoke()),
    );

    blocTest(
      'should ignore proximity events when state is an ErrorState',
      build: create,
      seed: () => const DisclosureError(error: GenericError('test', sourceError: 'test')),
      act: (bloc) => bloc.add(const DisclosureCloseProximityEventReceived(BleDisconnected())),
      expect: () => [],
      verify: (bloc) => verifyNever(cancelActiveSessionUseCase.invoke()),
    );

    blocTest(
      'should ignore proximity events after pin validation started',
      setUp: () {
        when(startDisclosureUseCase.invoke(any)).thenAnswer((_) async {
          return Result.success(emptyRequest(sessionType: .closeProximity, type: .regular));
        });
        when(getMostRecentWalletEventUseCase.invoke()).thenAnswer((_) async => WalletMockData.disclosureEvent);
      },
      build: create,
      act: (bloc) async {
        // Trigger session start
        bloc.add(const DisclosureSessionStarted(StartDisclosureRequest.closeProximity()));
        await pumpEventQueue();
        // Move to confirm pin page
        bloc.add(const DisclosureShareRequestedCardsApproved());
        await pumpEventQueue();
        // Pretend user has entered a PIN
        bloc.add(const DisclosurePinValidationStarted());
        await pumpEventQueue();
        // Trigger a disconnect event (should be ignored as user already entered PIN)
        bleEventController.add(const BleDisconnected());
        await pumpEventQueue();
        // Notify BLoC about pin confirmation, triggering final success state
        bloc.add(const DisclosurePinConfirmed());
      },
      expect: () => [isA<DisclosureConfirmDataAttributes>(), isA<DisclosureConfirmPin>(), isA<DisclosureSuccess>()],
      verify: (bloc) => verifyNever(cancelActiveSessionUseCase.invoke()),
    );
  });
}

// Helper method, creates an empty StartDisclosureReadyToDisclose event
StartDisclosureReadyToDisclose emptyRequest({
  required DisclosureSessionType sessionType,
  required DisclosureType type,
}) => StartDisclosureReadyToDisclose(
  relyingParty: WalletMockData.organization,
  requestPurpose: 'requestPurpose'.untranslated,
  sessionType: sessionType,
  type: type,
  sharedDataWithOrganizationBefore: false,
  cardRequests: [],
);

// Helper method, creates an empty StartDisclosureMissingAttributes event
StartDisclosureMissingAttributes missingAttributesRequest({
  required DisclosureSessionType sessionType,
}) => StartDisclosureMissingAttributes(
  relyingParty: WalletMockData.organization,
  sessionType: sessionType,
  missingAttributes: [],
);
