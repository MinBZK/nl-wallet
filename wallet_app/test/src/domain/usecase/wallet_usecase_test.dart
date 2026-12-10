import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/wallet_usecase.dart';
import 'package:wallet/src/util/extension/core_error_extension.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../mocks/wallet_mocks.mocks.dart';

void main() {
  test('should map non Core-/ApplicationErrors into a GenericError', () async {
    final sourceException = Exception('Non Core-/ApplicationError');
    final usecase = TestUseCase();
    final result = await usecase.tryCatch(
      () {
        return throw sourceException;
      },
      '[errorDescription]',
    );

    expect(result.error, isA<GenericError>());
    expect(result.error?.sourceError, sourceException);
  });

  group('handleAppError tests', () {
    test('should forward an ApplicationError as is', () async {
      final sourceError = Exception('sourceError');
      final error = ExternalScannerError(sourceError: sourceError);
      final errorStream = Stream.error(error).handleAppError('[errorDescription]');

      expect(
        errorStream,
        emitsError(
          isA<ExternalScannerError>().having(
            (error) => error.sourceError,
            'sourceError matches',
            sourceError,
          ),
        ),
      );
    });

    test('should map and forward a CoreError', () async {
      final sourceException = const CoreHardwareKeyUnsupportedError('test');
      final errorStream = Stream.error(sourceException).handleAppError('[errorDescription]');

      expect(errorStream, emitsError(isA<HardwareUnsupportedError>()));
    });

    test('should wrap a normal exception in GenericError', () async {
      final sourceException = Exception('Non Core-/ApplicationError');
      final errorStream = Stream.error(sourceException).handleAppError('[errorDescription]');

      expect(
        errorStream,
        emitsError(
          isA<GenericError>().having(
            (error) => error.sourceError,
            'sourceError matches',
            sourceException,
          ),
        ),
      );
    });

    test('should close the stream after the first error', () async {
      final source = StreamController<int>();
      final stream = source.stream.handleAppError('[errorDescription]');
      source
        ..add(1)
        ..addError(Exception('error'))
        ..add(2);

      await expectLater(stream, emitsInOrder([1, emitsError(isA<GenericError>()), emitsDone]));
      expect(source.hasListener, isFalse);
    });

    test('should cancel the source right away when cancelling the subscription', () async {
      final source = StreamController<int>();
      final subscription = source.stream.handleAppError('[errorDescription]').listen(null);
      await pumpEventQueue();

      expect(source.hasListener, isTrue);

      unawaited(subscription.cancel());
      expect(source.hasListener, isFalse);
    });

    test('should pause the source when pausing the subscription', () async {
      final source = StreamController<int>();
      final subscription = source.stream.handleAppError('[errorDescription]').listen(null);
      await pumpEventQueue();

      subscription.pause();

      expect(source.isPaused, isTrue);
      subscription.resume();
      expect(source.isPaused, isFalse);
      await subscription.cancel();
    });

    test('should not surface source errors after cancelling through the cancel future', () async {
      final source = StreamController<int>();
      final subscription = source.stream.handleAppError('[errorDescription]').listen(null);
      await pumpEventQueue();

      final cancelled = subscription.cancel();
      source.addError(const CoreStateError('locked'));

      await expectLater(cancelled, completes);
    });

    test('should still emit the error and close the stream when cancelling the source fails', () async {
      final source = StreamController<int>(onCancel: () => Future<void>.error(Exception('cancel failed')));
      final stream = source.stream.handleAppError('[errorDescription]');
      source.addError(Exception('error'));

      await expectLater(stream, emitsInOrder([emitsError(isA<GenericError>()), emitsDone]));
    });

    test('should still emit a GenericError and close the stream when the error mapping fails', () async {
      final previousNetworkRepository = CoreErrorExtension.networkRepository;
      addTearDown(() => CoreErrorExtension.networkRepository = previousNetworkRepository);
      final networkRepository = MockNetworkRepository();
      when(networkRepository.hasInternet()).thenThrow(Exception('connectivity check failed'));
      CoreErrorExtension.networkRepository = networkRepository;

      const sourceError = CoreNetworkError('offline');
      final stream = Stream<int>.error(sourceError).handleAppError('[errorDescription]');

      await expectLater(
        stream,
        emitsInOrder([
          emitsError(isA<GenericError>().having((error) => error.sourceError, 'sourceError', sourceError)),
          emitsDone,
        ]),
      );
    });
  });
}

class TestUseCase extends WalletUseCase {
  Future<bool> invoke() async => true;
}
