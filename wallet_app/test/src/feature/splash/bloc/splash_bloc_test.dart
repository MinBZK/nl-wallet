import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/model/wallet_state.dart';
import 'package:wallet/src/feature/splash/bloc/splash_bloc.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockGetWalletStateUseCase mockGetWalletStateUseCase;
  late MockGetRevocationCodeSavedUseCase mockGetRevocationCodeSavedUseCase;

  setUp(() {
    mockGetWalletStateUseCase = MockGetWalletStateUseCase();
    mockGetRevocationCodeSavedUseCase = MockGetRevocationCodeSavedUseCase();
  });

  blocTest(
    'should have the initial state',
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    verify: (bloc) => expect(bloc.state, SplashInitial()),
  );

  blocTest(
    'should fail app initialization if mockGetWalletStateUseCase throws',
    setUp: () => when(mockGetWalletStateUseCase.invoke()).thenThrow(StateError('error')),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    errors: () => [isA<StateError>()],
  );

  blocTest(
    'should redirect the user to onboarding when wallet state is WalletStateRegistration',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateUnregistered()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.onboarding)],
  );

  blocTest(
    'should redirect the user to revocationCode when wallet state is WalletStateEmpty and revocation code is not yet saved',
    setUp: () {
      when(mockGetWalletStateUseCase.invoke()).thenAnswer((_) async => const WalletStateEmpty());
      when(mockGetRevocationCodeSavedUseCase.invoke()).thenAnswer((_) async => const Result.success(false));
    },
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.revocationCode)],
  );

  blocTest(
    'should redirect the user to pidRetrieval when wallet state is WalletStateEmpty and revocation code is saved',
    setUp: () {
      when(mockGetWalletStateUseCase.invoke()).thenAnswer((_) async => const WalletStateEmpty());
      when(mockGetRevocationCodeSavedUseCase.invoke()).thenAnswer((_) async => const Result.success(true));
    },
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.pidRetrieval)],
  );

  blocTest(
    'should also redirect the user to pidRetrieval when wallet state is WalletStateLocked with substate of WalletStateEmpty',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateLocked(WalletStateEmpty())),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.pidRetrieval)],
  );

  blocTest(
    'should redirect the user to dashboard when wallet state is WalletStateReady',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateReady()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.dashboard)],
  );

  blocTest(
    'should also redirect the user to dashboard when wallet state is WalletStateLocked with substate of WalletStateReady',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateLocked(WalletStateReady())),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.dashboard)],
  );

  blocTest(
    'should redirect the user to transfer when wallet state is WalletStateTransferPossible',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateTransferPossible()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.transfer)],
  );

  blocTest(
    'should redirect the user to transfer when wallet state is WalletStateTransferring with destination role',
    setUp: () => when(mockGetWalletStateUseCase.invoke()).thenAnswer(
      (_) async => const WalletStateTransferring(TransferRole.destination),
    ),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.transfer)],
  );

  blocTest(
    'should redirect the user to dashboard when wallet state is WalletStateTransferring with source role',
    setUp: () => when(mockGetWalletStateUseCase.invoke()).thenAnswer(
      (_) async => const WalletStateTransferring(TransferRole.source),
    ),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.dashboard)],
  );

  blocTest(
    'should redirect the user to blocked when wallet state is WalletStateWalletBlocked(blockedByWalletProvider)',
    setUp: () => when(mockGetWalletStateUseCase.invoke()).thenAnswer(
      (_) async => const WalletStateBlocked(BlockedReason.blockedByWalletProvider, canRegisterNewAccount: false),
    ),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.blocked)],
  );

  blocTest(
    'should NOT redirect the user to blocked when wallet state is WalletStateWalletBlocked(requiresAppUpdate)',
    setUp: () => when(mockGetWalletStateUseCase.invoke()).thenAnswer(
      (_) async => const WalletStateBlocked(BlockedReason.requiresAppUpdate, canRegisterNewAccount: false),
    ),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.none)],
  );

  blocTest(
    'should redirect the user to recoverSession when wallet state is WalletStateDisclosure',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateInDisclosureFlow()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.recoverSession)],
  );

  blocTest(
    'should redirect the user to recoverSession when wallet state is WalletStateIssuance',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateInIssuanceFlow()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.recoverSession)],
  );

  blocTest(
    'should redirect the user to dashboard when wallet state is WalletStatePinChange',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateInPinChangeFlow()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.dashboard)],
  );

  blocTest(
    'should redirect the user to pinRecovery when wallet state is WalletStateInPinRecoveryFlow',
    setUp: () => when(
      mockGetWalletStateUseCase.invoke(),
    ).thenAnswer((_) async => const WalletStateInPinRecoveryFlow()),
    build: () => SplashBloc(mockGetWalletStateUseCase, mockGetRevocationCodeSavedUseCase),
    act: (bloc) => bloc.add(const InitSplashEvent()),
    expect: () => [const SplashLoaded(.pinRecovery)],
  );
}
