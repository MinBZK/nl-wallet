import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/organization/detail/bloc/organization_detail_bloc.dart';

import '../../../../mocks/wallet_mock_data.dart';

void main() {
  blocTest(
    'should have the initial state',
    build: OrganizationDetailBloc.new,
    verify: (bloc) => expect(bloc.state, OrganizationDetailInitial()),
  );

  blocTest(
    'should invoke the lock usecase on MenuLockWalletPressed',
    build: OrganizationDetailBloc.new,
    act: (bloc) => bloc.add(
      OrganizationProvided(sharedDataWithOrganizationBefore: true, organization: WalletMockData.organization),
    ),
  );

  group('states', () {
    test('should compare OrganizationDetailInitial with equals', () {
      final a = OrganizationDetailInitial();
      final b = OrganizationDetailInitial();

      expect(a, b, reason: 'OrganizationDetailInitial instances should be equal');
    });

    test('should compare OrganizationDetailSuccess with equals', () {
      final a = OrganizationDetailSuccess(
        organization: WalletMockData.organization,
        sharedDataWithOrganizationBefore: true,
      );
      final b = OrganizationDetailSuccess(
        organization: WalletMockData.organization,
        sharedDataWithOrganizationBefore: true,
      );
      final c = OrganizationDetailSuccess(
        organization: WalletMockData.organization,
        sharedDataWithOrganizationBefore: false,
      );

      expect(a, b, reason: 'OrganizationDetailSuccess instances should a & b should be equal');
      expect(a, isNot(c), reason: 'OrganizationDetailSuccess instances should a & c should not be equal');
    });

    test('should compare OrganizationDetailFailure with equals', () {
      final a = const OrganizationDetailFailure(organizationId: '1');
      final b = const OrganizationDetailFailure(organizationId: '1');
      final c = const OrganizationDetailFailure(organizationId: 'other');

      expect(a, b, reason: 'OrganizationDetailFailure instances should a & b should be equal');
      expect(a, isNot(c), reason: 'OrganizationDetailFailure instances should a & c should not be equal');
    });
  });

  group('events', () {
    test('should compare OrganizationProvided with equals', () {
      final a = OrganizationProvided(sharedDataWithOrganizationBefore: true, organization: WalletMockData.organization);
      final b = OrganizationProvided(sharedDataWithOrganizationBefore: true, organization: WalletMockData.organization);
      final c = OrganizationProvided(
        sharedDataWithOrganizationBefore: false,
        organization: WalletMockData.organization,
      );

      expect(a, b, reason: 'OrganizationProvided instances should a & b should be equal');
      expect(a, isNot(c), reason: 'OrganizationProvided instances should a & c should not be equal');
    });
  });
}
