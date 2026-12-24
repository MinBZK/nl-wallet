import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/card/observe_wallet_card_usecase.dart';
import 'package:wallet/src/feature/card/data/bloc/card_data_bloc.dart';

import '../../../../mocks/wallet_mock_data.dart';
import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late ObserveWalletCardUseCase useCase;

  setUp(() {
    useCase = MockObserveWalletCardUseCase();
  });

  blocTest<CardDataBloc, CardDataState>(
    'should emit loading followed by the requested card',
    setUp: () {
      when(useCase.invoke(WalletMockData.card.attestationId!)).thenAnswer(
        (_) => Stream.value(WalletMockData.card),
      );
    },
    build: () => CardDataBloc(useCase),
    act: (bloc) async => bloc.add(CardDataLoadTriggered(WalletMockData.card.attestationId!)),
    expect: () async => [
      const CardDataLoadInProgress(),
      CardDataLoadSuccess(WalletMockData.card),
    ],
  );

  blocTest<CardDataBloc, CardDataState>(
    "should emit failure when the card can't be loaded",
    setUp: () {
      when(useCase.invoke(WalletMockData.card.attestationId!)).thenAnswer(
        (_) => Stream.error('no card'),
      );
    },
    build: () => CardDataBloc(useCase),
    act: (bloc) async => bloc.add(CardDataLoadTriggered(WalletMockData.card.attestationId!)),
    expect: () async => [const CardDataLoadInProgress(), const CardDataLoadFailure()],
  );
}
