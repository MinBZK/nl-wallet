import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/organization/detail/argument/organization_detail_screen_argument.dart';

import '../../../../mocks/wallet_mock_data.dart';

void main() {
  test(
    'should yield an identical object when serializing to and from Map<>',
    () {
      final expected = OrganizationDetailScreenArgument(
        organization: WalletMockData.organization,
        sharedDataWithOrganizationBefore: false,
      );
      final serialized = expected.toMap();
      final result = OrganizationDetailScreenArgument.fromMap(serialized);

      expect(result, expected);
    },
  );
}
