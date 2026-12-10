import 'package:bloc_test/bloc_test.dart';
import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/model/start_sign_result/start_sign_result.dart';
import 'package:wallet/src/feature/sign/bloc/sign_bloc.dart';

import '../../../mocks/wallet_mock_data.dart';
import '../../../mocks/wallet_mocks.dart';

// Currently signing is only supported by the mock build, only testing the bloc behaviour superficially.
void main() {
  late MockStartSignUseCase startSignUseCase;
  late MockRejectSignAgreementUseCase rejectSignAgreementUseCase;

  /// Create a new [SignBloc] configured with the (mocked) usecases
  SignBloc create() => SignBloc('uri', startSignUseCase, rejectSignAgreementUseCase);

  setUp(() {
    startSignUseCase = MockStartSignUseCase();
    rejectSignAgreementUseCase = MockRejectSignAgreementUseCase();
  });

  test('should have the correct initial state', () {
    expect(create().state, const SignLoadInProgress());
  });

  blocTest(
    'should emit generic error when startSignUseCase fails',
    setUp: () => when(
      startSignUseCase.invoke(any),
    ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
    build: create,
    expect: () => [isA<SignError>()],
  );

  blocTest(
    'should complete the happy flow up to SignSuccess',
    setUp: () => when(startSignUseCase.invoke(any)).thenAnswer((_) async {
      return Result.success(
        StartSignReadyToSign(
          document: WalletMockData.document,
          relyingParty: WalletMockData.organization,
          trustProvider: WalletMockData.organization,
          requestedCards: [],
        ),
      );
    }),
    build: create,
    act: (bloc) async {
      await pumpEventQueue();
      bloc.add(const SignOrganizationApproved());
      await pumpEventQueue();
      bloc.add(const SignAgreementChecked());
      await pumpEventQueue();
      bloc.add(const SignAgreementApproved());
      await pumpEventQueue();
      bloc.add(const SignPinConfirmed());
    },
    expect: () async => [
      isA<SignCheckOrganization>(),
      isA<SignCheckAgreement>(),
      isA<SignConfirmAgreement>(),
      isA<SignConfirmPin>(),
      isA<SignLoadInProgress>(),
      isA<SignSuccess>(),
    ],
  );

  blocTest(
    'should emit SignStopped when SignStopRequested is added and cancel succeeds',
    setUp: () {
      when(startSignUseCase.invoke(any)).thenAnswer(
        (_) async => Result.success(
          StartSignReadyToSign(
            document: WalletMockData.document,
            relyingParty: WalletMockData.organization,
            trustProvider: WalletMockData.organization,
            requestedCards: [],
          ),
        ),
      );
      when(rejectSignAgreementUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: create,
    act: (bloc) async {
      await pumpEventQueue();
      bloc.add(const SignStopRequested());
    },
    expect: () => [
      isA<SignCheckOrganization>(),
      isA<SignStopped>(),
    ],
  );

  blocTest(
    'should emit SignError when SignStopRequested is added and error occurs',
    setUp: () {
      when(startSignUseCase.invoke(any)).thenAnswer(
        (_) async => Result.success(
          StartSignReadyToSign(
            document: WalletMockData.document,
            relyingParty: WalletMockData.organization,
            trustProvider: WalletMockData.organization,
            requestedCards: [],
          ),
        ),
      );
      when(
        rejectSignAgreementUseCase.invoke(),
      ).thenAnswer((_) async => const Result.error(GenericError('test', sourceError: 'test')));
    },
    build: create,
    act: (bloc) async {
      await pumpEventQueue();
      bloc.add(const SignStopRequested());
    },
    expect: () => [
      isA<SignCheckOrganization>(),
      isA<SignError>(),
    ],
  );

  blocTest(
    'should go back to start (SignCheckOrganization) on SignBackPressed from SignConfirmPin',
    setUp: () => when(startSignUseCase.invoke(any)).thenAnswer((_) async {
      return Result.success(
        StartSignReadyToSign(
          document: WalletMockData.document,
          relyingParty: WalletMockData.organization,
          trustProvider: WalletMockData.organization,
          requestedCards: [],
        ),
      );
    }),
    build: create,
    act: (bloc) async {
      await pumpEventQueue();
      bloc.add(const SignOrganizationApproved());
      await pumpEventQueue();
      bloc.add(const SignAgreementChecked());
      await pumpEventQueue();
      bloc.add(const SignAgreementApproved());
      await pumpEventQueue();
      bloc.add(const SignBackPressed());
      await pumpEventQueue();
      bloc.add(const SignBackPressed());
      await pumpEventQueue();
      bloc.add(const SignBackPressed());
    },
    expect: () => [
      isA<SignCheckOrganization>(),
      isA<SignCheckAgreement>(),
      isA<SignConfirmAgreement>(),
      isA<SignConfirmPin>(),
      isA<SignConfirmAgreement>().having((s) => s.afterBackPressed, 'afterBackPressed', true),
      isA<SignCheckAgreement>().having((s) => s.afterBackPressed, 'afterBackPressed', true),
      isA<SignCheckOrganization>().having((s) => s.afterBackPressed, 'afterBackPressed', true),
    ],
  );
}
