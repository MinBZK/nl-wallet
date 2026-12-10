import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/network/network_repository.dart';
import 'package:wallet/src/domain/model/pin/check_pin_result.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/pin/check_pin_usecase.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late CheckPinUseCase checkPinUseCase;
  late NetworkRepository networkRepository;

  setUp(() {
    checkPinUseCase = MockCheckPinUseCase();
    networkRepository = Mocks.create();
  });

  void triggerValidateFromCleanBloc(PinBloc bloc, Result<String?> Function() respondWith) {
    when(checkPinUseCase.invoke('100000')).thenAnswer((_) async => respondWith());
    bloc.add(const PinDigitPressed(1));
    bloc.add(const PinDigitPressed(0));
    bloc.add(const PinDigitPressed(0));
    bloc.add(const PinDigitPressed(0));
    bloc.add(const PinDigitPressed(0));
    bloc.add(const PinDigitPressed(0));
  }

  group('Pin entry', () {
    blocTest<PinBloc, PinState>(
      'should increase the PinEntryInProgress counter with every pressed digit and start validating at 6 characters',
      setUp: () => when(checkPinUseCase.invoke('333333')).thenAnswer((_) async => const Result.success(null)),
      build: () => PinBloc(checkPinUseCase),
      act: (bloc) {
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
      },
      expect: () => [
        const PinEntryInProgress(1),
        const PinEntryInProgress(2),
        const PinEntryInProgress(3),
        const PinEntryInProgress(4),
        const PinEntryInProgress(5),
        const PinValidateInProgress(),
        const PinValidateSuccess(),
      ],
    );

    blocTest<PinBloc, PinState>(
      'should decrease the PinEntryInProgress counter when backspace is pressed',
      build: () => PinBloc(checkPinUseCase),
      act: (bloc) {
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinDigitPressed(3));
        bloc.add(const PinBackspacePressed());
        bloc.add(const PinBackspacePressed());
      },
      expect: () => [
        const PinEntryInProgress(1),
        const PinEntryInProgress(2),
        const PinEntryInProgress(1, afterBackspacePressed: true),
        const PinEntryInProgress(0, afterBackspacePressed: true),
      ],
    );
  });

  blocTest<PinBloc, PinState>(
    'should result in PinValidateFailure with 3 leftover attempts for WalletInstructionResult.IncorrectPin',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => Result.error(CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: 'test')),
    ),
    expect: () => [const PinValidateFailure(attemptsLeftInRound: 3, isFinalRound: false)],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateFailure with final round for WalletInstructionResult.IncorrectPin',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => Result.error(
        CheckPinError(
          CheckPinResultIncorrect(attemptsLeftInRound: 1, isFinalRound: true),
          sourceError: 'test',
        ),
      ),
    ),
    expect: () => [const PinValidateFailure(attemptsLeftInRound: 1, isFinalRound: true)],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateBlocked for WalletInstructionResult.Blocked',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => Result.error(CheckPinError(CheckPinResultBlocked(), sourceError: 'test')),
    ),
    expect: () => [const PinValidateBlocked()],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateTimeout for WalletInstructionResult.Timeout',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => Result.error(CheckPinError(CheckPinResultTimeout(timeoutMillis: 1000), sourceError: 'test')),
    ),
    expect: () => [isA<PinValidateTimeout>()],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateGenericError for CheckPinResultGenericError',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => const Result.error(GenericError(CoreGenericError('generic'), sourceError: 'test')),
    ),
    expect: () => [isA<PinValidateError>()],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateNetworkError with true as hasInternet flag for CheckPinResultServerError',
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => const Result.error(NetworkError(hasInternet: true, sourceError: 'test')),
    ),
    expect: () => [
      isA<PinValidateError>().having(
        (state) => (state.error as NetworkError).hasInternet,
        'hasInternet should be true',
        isTrue,
      ),
    ],
    skip: 6,
  );
  blocTest<PinBloc, PinState>(
    'should result in PinValidateNetworkError with false as hasInternet flag for CheckPinResultServerError',
    setUp: () => when(networkRepository.hasInternet()).thenAnswer((realInvocation) async => false),
    build: () => PinBloc(checkPinUseCase),
    act: (bloc) => triggerValidateFromCleanBloc(
      bloc,
      () => const Result.error(NetworkError(hasInternet: false, sourceError: 'test')),
    ),
    expect: () => [
      isA<PinValidateError>().having(
        (state) => (state.error as NetworkError).hasInternet,
        'hasInternet should be false',
        isFalse,
      ),
    ],
    skip: 6,
  );
}
