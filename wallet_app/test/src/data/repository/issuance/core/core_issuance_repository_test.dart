import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/issuance/core/core_issuance_repository.dart';
import 'package:wallet/src/domain/model/card/wallet_card.dart';
import 'package:wallet/src/util/mapper/mapper.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/core_mock_data.dart';
import '../../../../mocks/wallet_mock_data.dart';
import '../../../../mocks/wallet_mocks.dart';

void main() {
  late CoreIssuanceRepository repository;
  late MockTypedWalletCore mockTypedWalletCore;
  late Mapper<AttestationPresentation, WalletCard> mockAttestationMapper;

  setUp(() {
    mockTypedWalletCore = MockTypedWalletCore();
    mockAttestationMapper = MockMapper<AttestationPresentation, WalletCard>();
    repository = CoreIssuanceRepository(
      mockTypedWalletCore,
      mockAttestationMapper,
      MockMapper(),
      MockMapper(),
      MockMapper(),
      MockMapper(),
    );
  });

  group('issueCardsForReview', () {
    test('pin is forwarded to wallet core and the issued cards are returned', () async {
      when(mockTypedWalletCore.issueCredentialsForReview(any)).thenAnswer(
        (_) async => const IssueCredentialsResult.ok([]),
      );

      final cards = await repository.issueCardsForReview('123123');

      verify(mockTypedWalletCore.issueCredentialsForReview('123123')).called(1);
      expect(cards, isEmpty);
    });

    test('instruction error is thrown', () async {
      const error = WalletInstructionError.blocked();
      when(mockTypedWalletCore.issueCredentialsForReview(any)).thenAnswer(
        (_) async => const IssueCredentialsResult.instructionError(error: error),
      );

      expect(() => repository.issueCardsForReview('123123'), throwsA(error));
    });
  });

  group('discloseForIssuance', () {
    test('no issuable attestations results in no cards', () async {
      when(mockTypedWalletCore.continueDisclosureBasedIssuance(any, any)).thenAnswer(
        (_) async => const DisclosureBasedIssuanceInstructionResult.ok(
          DisclosureBasedIssuanceResult.noIssuableAttestations(),
        ),
      );

      final result = await repository.discloseForIssuance('123123', [0]);

      expect(result, isEmpty);
    });

    test('cards issued for review are mapped to wallet cards', () async {
      when(mockAttestationMapper.mapList([CoreMockData.attestation])).thenReturn([WalletMockData.card]);
      when(mockTypedWalletCore.continueDisclosureBasedIssuance(any, any)).thenAnswer(
        (_) async => const DisclosureBasedIssuanceInstructionResult.ok(
          DisclosureBasedIssuanceResult.issuedForReview([CoreMockData.attestation]),
        ),
      );

      final result = await repository.discloseForIssuance('123123', [0]);

      expect(result, [WalletMockData.card]);
    });
  });

  group('commitIssuedCards', () {
    test('call is forwarded to wallet core', () async {
      await repository.commitIssuedCards();

      verify(mockTypedWalletCore.commitIssuedCredentials()).called(1);
    });
  });
}
