import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/disclosure/accept_disclosure_usecase.dart';
import 'package:wallet/src/domain/usecase/disclosure/impl/accept_disclosure_usecase_impl.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late AcceptDisclosureUseCase usecase;
  final mockRepo = Mocks.create<DisclosureRepository>() as MockDisclosureRepository;

  setUp(() {
    usecase = AcceptDisclosureUseCaseImpl(mockRepo, []);
  });

  test('should result in an error when acceptDisclosure throws', () async {
    when(mockRepo.acceptDisclosure(any, any)).thenAnswer((_) async => throw const CoreGenericError('expected error'));
    final result = await usecase.invoke('123123');

    expect(result.hasError, isTrue);
  });

  test('should result in an error when acceptDisclosure returns an instruction error', () async {
    when(mockRepo.acceptDisclosure(any, any)).thenThrow(
      const WalletInstructionError.incorrectPin(attemptsLeftInRound: 3, isFinalRound: false),
    );
    final result = await usecase.invoke('123123');

    expect(result.hasError, isTrue);
    expect(result.error, isA<CheckPinError>());
  });

  test('should result in ok when acceptDisclosure succeeds', () async {
    when(mockRepo.acceptDisclosure(any, any)).thenAnswer((_) async => 'https://example.org');
    final result = await usecase.invoke('123123');

    expect(result.hasError, isFalse);
    expect(result.value, 'https://example.org');
  });
}
