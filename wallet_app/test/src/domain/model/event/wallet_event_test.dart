import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  test('should compare DeletionEvents and expose shared attributes', () {
    final event = WalletEvent.deletion(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      card: WalletMockData.card,
    );
    final identicalEvent = WalletEvent.deletion(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      card: WalletMockData.card,
    );
    final differentEvent = WalletEvent.deletion(
      dateTime: DateTime(2025),
      status: EventStatus.success,
      card: WalletMockData.card,
    );

    expect(event, identicalEvent);
    expect(event, isNot(equals(differentEvent)));
    expect(event.sharedAttributes, WalletMockData.card.attributes);
  });

  test('should compare DisclosureEvents and expose shared attributes', () {
    final event = WalletEvent.disclosure(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      purpose: 'purpose'.untranslated,
      cards: [WalletMockData.card],
      type: DisclosureType.regular,
    );
    final identicalEvent = WalletEvent.disclosure(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      purpose: 'purpose'.untranslated,
      cards: [WalletMockData.card],
      type: DisclosureType.regular,
    );
    final differentEvent = WalletEvent.disclosure(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      purpose: 'purpose'.untranslated,
      cards: [WalletMockData.card],
      type: DisclosureType.login,
    );

    expect(event, identicalEvent);
    expect(event, isNot(equals(differentEvent)));
  });

  test('should compare IssuanceEvents and expose shared attributes', () {
    final event = WalletEvent.issuance(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      card: WalletMockData.card,
      eventType: IssuanceEventType.cardIssued,
    );
    final identicalEvent = WalletEvent.issuance(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      card: WalletMockData.card,
      eventType: IssuanceEventType.cardIssued,
    );
    final differentEvent = WalletEvent.issuance(
      dateTime: DateTime(2024),
      status: EventStatus.cancelled,
      card: WalletMockData.card,
      eventType: IssuanceEventType.cardIssued,
    );

    expect(event, identicalEvent);
    expect(event, isNot(equals(differentEvent)));
  });

  test('should compare SignEvents and expose shared attributes', () {
    final event = WalletEvent.sign(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      document: WalletMockData.document,
    );
    final identicalEvent = WalletEvent.sign(
      dateTime: DateTime(2024),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      document: WalletMockData.document,
    );
    final differentEvent = WalletEvent.sign(
      dateTime: DateTime(2023),
      status: EventStatus.success,
      relyingParty: WalletMockData.organization,
      document: WalletMockData.document,
    );

    expect(event, identicalEvent);
    expect(event, isNot(equals(differentEvent)));
  });
}
