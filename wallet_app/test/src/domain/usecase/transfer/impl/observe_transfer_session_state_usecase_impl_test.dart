import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/transfer/transfer_session_state.dart';
import 'package:wallet/src/domain/usecase/transfer/impl/observe_transfer_session_state_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late ObserveTransferSessionStateUseCaseImpl useCase;
  late MockTransferRepository mockTransferRepository;

  setUp(() {
    mockTransferRepository = MockTransferRepository();
    useCase = ObserveTransferSessionStateUseCaseImpl(mockTransferRepository);
  });

  test('should emit success and complete when repository returns success immediately', () async {
    when(mockTransferRepository.getWalletTransferState()).thenAnswer((_) async => TransferSessionState.success);

    final stream = useCase.invoke();

    await expectLater(
      stream,
      emitsInOrder([
        TransferSessionState.success,
        emitsDone,
      ]),
    );
    verify(mockTransferRepository.getWalletTransferState()).called(1);
  });

  test('should emit processing then success and complete', () async {
    bool firstCall = true;
    when(mockTransferRepository.getWalletTransferState()).thenAnswer((_) async {
      final first = firstCall;
      firstCall = false;
      return first ? TransferSessionState.uploaded : TransferSessionState.success;
    });

    final stream = useCase.invoke();

    await expectLater(
      stream,
      emitsInOrder([
        TransferSessionState.uploaded,
        TransferSessionState.success,
        emitsDone,
      ]),
    );
    verify(mockTransferRepository.getWalletTransferState()).called(2);
  });

  test('should emit cancelled and complete when repository returns cancelled immediately', () async {
    when(mockTransferRepository.getWalletTransferState()).thenAnswer((_) async => TransferSessionState.cancelled);

    final stream = useCase.invoke();

    await expectLater(
      stream,
      emitsInOrder([
        TransferSessionState.cancelled,
        emitsDone,
      ]),
    );
    verify(mockTransferRepository.getWalletTransferState()).called(1);
  });

  test('should emit error and complete when repository returns error immediately', () async {
    when(mockTransferRepository.getWalletTransferState()).thenAnswer((_) async => TransferSessionState.error);

    final stream = useCase.invoke();

    await expectLater(
      stream,
      emitsInOrder([
        TransferSessionState.error,
        emitsDone,
      ]),
    );
    verify(mockTransferRepository.getWalletTransferState()).called(1);
  });

  test(
    'should emit the error thrown by the repository as an ApplicationError (or more specifically GenericError in this case)',
    () async {
      when(mockTransferRepository.getWalletTransferState()).thenAnswer(
        (_) async => throw Exception('test error'),
      );

      final stream = useCase.invoke();

      await expectLater(
        stream,
        emitsInOrder([emitsError(isA<GenericError>())]),
      );
      verify(mockTransferRepository.getWalletTransferState()).called(1);
    },
  );
}
