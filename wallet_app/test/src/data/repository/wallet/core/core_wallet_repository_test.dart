import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/repository/wallet/core/core_wallet_repository.dart';
import 'package:wallet/src/util/mapper/wallet/wallet_state_mapper.dart';
import 'package:wallet/src/wallet_core/typed/typed_wallet_core.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/core_mock_data.dart';
import '../../../../mocks/wallet_mocks.dart';

const _kValidPin = '112233';

void main() {
  late CoreWalletRepository repo;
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
    repo = CoreWalletRepository(core, WalletStateMapper());
  });

  group('locked state', () {
    test('should default locked to true', () async {
      expect(await repo.isLockedStream.first, true);
    });

    test('should update the locked state when unlocked', () async {
      // Setup to make sure wallet is registered and can be unlocked
      await repo.createWallet(_kValidPin);
      await repo.lockWallet();

      unawaited(expectLater(repo.isLockedStream, emitsInOrder([true, false])));
      await repo.unlockWallet(_kValidPin);
    });

    test('should update the locked state when locked', () async {
      // Setup to make sure wallet is registered and can is unlocked
      await repo.createWallet(_kValidPin);

      unawaited(expectLater(repo.isLockedStream, emitsInOrder([false, true])));
      await repo.lockWallet();
    });

    test('should not update the locked state when an incorrect pin is provided', () async {
      unawaited(expectLater(repo.isLockedStream, emitsInOrder([true])));
      await repo.createWallet('invalid');
    });

    test('should not be possible to unlock when not registered', () async {
      expect(() => repo.unlockWallet(_kValidPin), throwsStateError);
    });
  });

  group('registered state', () {
    test('should default the registered state to false', () async {
      final registered = await repo.isRegistered();
      expect(registered, false);
    });
    test('should be registered after wallet creation', () async {
      await repo.createWallet(_kValidPin);

      final registered = await repo.isRegistered();

      expect(registered, true);
    });
  });

  group('wallet creation', () {
    test('should be unlocked after registration', () async {
      unawaited(expectLater(repo.isLockedStream, emitsInOrder([true, false])));
      await repo.createWallet(_kValidPin);
    });
  });

  group('reset wallet', () {
    test('should pass a wallet reset on to core', () async {
      await repo.resetWallet();
      verify(core.resetWallet()).called(1);
    });
  });

  group('leftover attempts', () {
    test('should expose the correct amount of leftover pin attempts in the result', () async {
      await repo.createWallet(_kValidPin);
      await repo.lockWallet();

      when(core.unlockWallet(any)).thenAnswer(
        (_) async => const WalletInstructionResult.instructionError(
          error: WalletInstructionError.incorrectPin(
            attemptsLeftInRound: 1337,
            isFinalRound: false,
          ),
        ),
      );

      const expected = WalletInstructionResult.instructionError(
        error: WalletInstructionError.incorrectPin(
          attemptsLeftInRound: 1337,
          isFinalRound: false,
        ),
      );
      final result = await repo.unlockWallet('invalid');

      expect(result, expected);
    });

    test('should exit the app when locking fails', () async {
      await repo.createWallet(_kValidPin);
      when(core.lockWallet()).thenAnswer((realInvocation) async => throw 'failed to lock');
      var exitCodeUsed = -1;
      repo.exit = (code) => exitCodeUsed = code;
      await repo.lockWallet();

      expect(exitCodeUsed, 1);
    });
  });

  group('contains pid', () {
    test('should return true when the wallet contains pid', () async {
      const samplePidCard = AttestationPresentation(
        identity: AttestationIdentity.fixed(id: '0'),
        attestationType: 'pid',
        format: .SdJwt,
        displayMetadata: [DisplayMetadata(locale: 'nl', name: 'card name')],
        attributes: [],
        issuer: CoreMockData.organization,
        validityStatus: ValidityStatus_Valid(validUntil: null),
      );
      when(core.observeCards()).thenAnswer((_) => Stream.value([samplePidCard]));
      final result = await repo.containsPid();

      expect(result, isTrue);
    });

    test('should return false when the wallet does not contain pid', () async {
      when(core.observeCards()).thenAnswer((_) => Stream.value([]));
      final result = await repo.containsPid();

      expect(result, isFalse);
    });
  });

  test('should pass unlockWalletWithBiometrics through to the core', () async {
    when(core.isRegistered()).thenAnswer((_) async => true);
    await repo.unlockWalletWithBiometrics();

    verify(core.unlockWithBiometrics()).called(1);
  });

  test('should throw when calling unlockWalletWithBiometrics while not registered', () async {
    await expectLater(() async => repo.unlockWalletWithBiometrics(), throwsA(isA<StateError>()));
  });

  test('should return false and not get stuck when observeCards returns an empty stream', () async {
    when(core.isRegistered()).thenAnswer((_) async => true);
    when(core.observeCards()).thenAnswer((_) => PublishSubject());

    await expectLater(await repo.containsPid(), isFalse);
  });
}
