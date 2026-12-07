import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/pid/continue_pid_issuance_usecase.dart';
import 'package:wallet/src/domain/usecase/pid/impl/continue_pid_issuance_usecase_impl.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late ContinuePidIssuanceUseCase usecase;
  final mockRepo = Mocks.create<PidRepository>() as MockPidRepository;

  setUp(() {
    usecase = ContinuePidIssuanceUseCaseImpl(mockRepo);
  });

  group('PidIssuance Status Verification', () {
    test('PidIssuanceSuccess is emitted when the repository succeeds', () async {
      const samplePidIssuanceUri = 'https://example.org';
      when(mockRepo.continuePidIssuance(samplePidIssuanceUri)).thenAnswer((_) async {});

      final result = await usecase.invoke(samplePidIssuanceUri);
      expect(result.hasError, isFalse);
      verify(mockRepo.continuePidIssuance(samplePidIssuanceUri)).called(1);
    });

    test('PidIssuanceError is emitted with the thrown redirectError', () async {
      const samplePidIssuanceUri = 'https://example.org';
      when(mockRepo.continuePidIssuance(samplePidIssuanceUri)).thenAnswer(
        (_) async => throw const CoreRedirectUriError(
          'expected error',
          redirectError: RedirectError.accessDenied,
        ),
      );

      final result = await usecase.invoke(samplePidIssuanceUri);
      expect(result.hasError, isTrue);
      expect(
        result.error,
        isA<RedirectUriError>().having(
          (error) => error.redirectError,
          'type is accessDenied',
          RedirectError.accessDenied,
        ),
      );
    });
  });
}
