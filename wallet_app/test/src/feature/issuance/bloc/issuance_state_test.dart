import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/feature/issuance/bloc/issuance_bloc.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  final newCard = WalletMockData.card.copyWith(attestationId: null);

  test('should advance the offer from issuer confirmation through retrieval and review', () {
    final states = [
      IssuanceConfirmIssuer(organization: WalletMockData.organization),
      IssuanceProvidePinToRetrieveCards(organization: WalletMockData.organization),
      IssuanceReviewRetrievedCards(cards: [newCard]),
      IssuanceCompleted(addedCards: [newCard]),
    ];
    expect(states.map((state) => state.stepperProgress), [
      for (final step in [2, 3, 4, 5]) FlowProgress(currentStep: step, totalSteps: 5),
    ]);
  });

  test('should advance the disclosure based offer through the same steps as the offer', () {
    final states = [
      IssuanceCheckOrganization(
        organization: WalletMockData.organization,
        cardRequests: const [],
        purpose: 'purpose'.untranslated,
      ),
      const IssuanceProvidePinForDisclosure(selectedIndices: []),
      IssuanceReviewRetrievedCards(cards: [newCard]),
      IssuanceCompleted(addedCards: [newCard]),
    ];
    expect(states.map((state) => state.stepperProgress), [
      for (final step in [2, 3, 4, 5]) FlowProgress(currentStep: step, totalSteps: 5),
    ]);
  });
}
