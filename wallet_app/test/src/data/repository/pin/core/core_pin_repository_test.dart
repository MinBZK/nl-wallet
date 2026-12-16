import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/repository/pin/core/core_pin_repository.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/util/mapper/pin/pin_validation_error_mapper.dart';
import 'package:wallet/src/wallet_core/typed/typed_wallet_core.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/wallet_mocks.dart';

const _kValidPin = '112233';

void main() {
  late CorePinRepository repo;
  final MockTypedWalletCore core = Mocks.create<TypedWalletCore>() as MockTypedWalletCore;
  late BehaviorSubject<bool> mockLockedStream;

  setUp(() {
    var registered = false;
    mockLockedStream = BehaviorSubject.seeded(true);
    when(core.isLocked).thenAnswer((_) => mockLockedStream);
    when(core.isRegistered()).thenAnswer((_) async => registered);
    when(core.register(any)).thenAnswer((_) async {
      registered = true;
      mockLockedStream.add(false);
    });
    when(core.unlockWallet(any)).thenAnswer((realInvocation) async {
      final pinIsValid = realInvocation.positionalArguments.first == _kValidPin;
      mockLockedStream.add(!pinIsValid);
      if (pinIsValid) return const WalletInstructionResult.ok();
      return const WalletInstructionResult.instructionError(
        error: WalletInstructionError.incorrectPin(
          attemptsLeftInRound: 3,
          isFinalRound: false,
        ),
      );
    });
    when(core.lockWallet()).thenAnswer((realInvocation) async => mockLockedStream.add(true));
    repo = CorePinRepository(core, PinValidationErrorMapper());
  });
  group('pin validation', () {
    test('should throw a PinValidationError when checking an invalid pin', () async {
      when(core.isValidPin(any)).thenAnswer((realInvocation) async => PinValidationResult.TooFewUniqueDigits);
      expect(() async => repo.validatePin('000000'), throwsA(isA<PinValidationError>()));
    });

    test('should complete without throwing when checking a valid pin', () async {
      when(core.isValidPin(any)).thenAnswer((realInvocation) async => PinValidationResult.Ok);
      expect(repo.validatePin('112233'), completes);
    });
  });

  test('should pass checkPin through to the core', () async {
    when(core.isRegistered()).thenAnswer((_) async => true);
    await repo.checkPin('123123');

    verify(core.checkPin('123123')).called(1);
  });

  test('should throw when calling checkPin while not registered', () async {
    await expectLater(() async => repo.checkPin('143245'), throwsA(isA<StateError>()));
  });

  test('should pass changePin through to the core', () async {
    when(core.isRegistered()).thenAnswer((_) async => true);
    await repo.changePin('123123', '321321');

    verify(core.changePin('123123', '321321')).called(1);
  });

  test('should throw when calling changePin while not registered', () async {
    await expectLater(() async => repo.changePin('143242', '324942'), throwsA(isA<StateError>()));
  });

  test('should pass continueChangePin through to the core', () async {
    when(core.isRegistered()).thenAnswer((_) async => true);
    await repo.continueChangePin('321321');

    verify(core.continueChangePin('321321')).called(1);
  });

  test('should throw when calling continueChangePin while not registered', () async {
    await expectLater(() async => repo.continueChangePin('324942'), throwsA(isA<StateError>()));
  });

  test('should pass createPinRecoveryRedirectUri through to the core', () async {
    const uri = 'https://example.com';
    when(core.createPinRecoveryRedirectUri()).thenAnswer((_) async => uri);
    final result = await repo.createPinRecoveryRedirectUri();

    expect(result, uri);
    verify(core.createPinRecoveryRedirectUri()).called(1);
  });

  test('should pass continuePinRecovery through to the core', () async {
    const uri = 'https://example.com/callback';
    await repo.continuePinRecovery(uri);

    verify(core.continuePinRecovery(uri)).called(1);
  });

  test('should pass completePinRecovery through to the core', () async {
    const pin = '123456';
    await repo.completePinRecovery(pin);

    verify(core.completePinRecovery(pin)).called(1);
  });

  test('should pass cancelPinRecovery through to the core', () async {
    await repo.cancelPinRecovery();
    verify(core.cancelPinRecovery()).called(1);
  });
}
