import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/history/detail/bloc/history_detail_bloc.dart';

import '../../../../mocks/wallet_mock_data.dart';

void main() {
  group('HistoryDetailInitial', () {
    test('should support value equality', () {
      expect(
        const HistoryDetailInitial(),
        const HistoryDetailInitial(),
      );
    });
  });

  group('HistoryDetailLoadInProgress', () {
    test('should support value equality', () {
      expect(
        const HistoryDetailLoadInProgress(),
        const HistoryDetailLoadInProgress(),
      );
    });
  });

  group('HistoryDetailLoadSuccess', () {
    test('should support value equality', () {
      expect(
        HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
      );
    });

    test('should support value in-equality', () {
      expect(
        HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        isNot(HistoryDetailLoadSuccess(WalletMockData.deletionEvent)),
      );
    });
  });

  group('HistoryDetailLoadFailure', () {
    test('should support value equality', () {
      expect(
        const HistoryDetailLoadFailure(GenericError('test', sourceError: '')),
        const HistoryDetailLoadFailure(GenericError('test', sourceError: '')),
      );
    });
    test('should support value in-equality', () {
      expect(
        const HistoryDetailLoadFailure(GenericError('test', sourceError: '')),
        isNot(const HistoryDetailLoadFailure(GenericError('alt', sourceError: ''))),
      );
    });
  });
}
