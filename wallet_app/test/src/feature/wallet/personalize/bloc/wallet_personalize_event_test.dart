import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/wallet/personalize/bloc/wallet_personalize_bloc.dart';

void main() {
  group('WalletPersonalizeLoginWithDigidClicked', () {
    test('should support value comparisons', () {
      expect(
        WalletPersonalizeLoginWithDigidClicked(),
        WalletPersonalizeLoginWithDigidClicked(),
      );
    });
  });

  group('WalletPersonalizeUpdateState', () {
    test('should support value comparisons', () {
      const state = WalletPersonalizeInitial();
      expect(
        const WalletPersonalizeUpdateState(state),
        const WalletPersonalizeUpdateState(state),
      );
    });

    test('should be different when state is different', () {
      expect(
        const WalletPersonalizeUpdateState(WalletPersonalizeInitial()),
        isNot(const WalletPersonalizeUpdateState(WalletPersonalizeLoadingIssuanceUrl())),
      );
    });
  });

  group('WalletPersonalizeContinuePidIssuance', () {
    test('should support value comparisons', () {
      expect(
        const WalletPersonalizeContinuePidIssuance('url'),
        const WalletPersonalizeContinuePidIssuance('url'),
      );
    });

    test('should be different when authUrl is different', () {
      expect(
        const WalletPersonalizeContinuePidIssuance('url1'),
        isNot(const WalletPersonalizeContinuePidIssuance('url2')),
      );
    });
  });

  group('WalletPersonalizePidRetrieved', () {
    test('should support value comparisons', () {
      final attributes = [
        DataAttribute.untranslated(
          key: 'key',
          label: 'label',
          value: const StringValue('value'),
        ),
      ];
      expect(
        WalletPersonalizePidRetrieved(attributes),
        WalletPersonalizePidRetrieved(attributes),
      );
    });

    test('should be different when attributes are different', () {
      expect(
        WalletPersonalizePidRetrieved([
          DataAttribute.untranslated(
            key: 'key',
            label: 'label',
            value: const StringValue('value'),
          ),
        ]),
        isNot(
          WalletPersonalizePidRetrieved([
            DataAttribute.untranslated(
              key: 'key',
              label: 'label',
              value: const StringValue('different value'),
            ),
          ]),
        ),
      );
    });
  });

  group('WalletPersonalizeLoginWithDigidFailed', () {
    test('should support value comparisons', () {
      const error = GenericError('error', sourceError: 'source');
      expect(
        const WalletPersonalizeLoginWithDigidFailed(error: error, cancelledByUser: true),
        const WalletPersonalizeLoginWithDigidFailed(error: error, cancelledByUser: true),
      );
    });

    test('should be different when error is different', () {
      expect(
        const WalletPersonalizeLoginWithDigidFailed(
          error: GenericError('error1', sourceError: 'source'),
          cancelledByUser: true,
        ),
        isNot(
          const WalletPersonalizeLoginWithDigidFailed(
            error: GenericError('error2', sourceError: 'source'),
            cancelledByUser: true,
          ),
        ),
      );
    });

    test('should be different when cancelledByUser is different', () {
      const error = GenericError('error', sourceError: 'source');
      expect(
        const WalletPersonalizeLoginWithDigidFailed(error: error, cancelledByUser: true),
        isNot(const WalletPersonalizeLoginWithDigidFailed(error: error, cancelledByUser: false)),
      );
    });
  });

  group('WalletPersonalizeAcceptPidFailed', () {
    test('should support value comparisons', () {
      const error = GenericError('error', sourceError: 'source');
      expect(
        const WalletPersonalizeAcceptPidFailed(error: error),
        const WalletPersonalizeAcceptPidFailed(error: error),
      );
    });
  });

  group('WalletPersonalizeOfferingAccepted', () {
    test('should support value comparisons', () {
      final attributes = [
        DataAttribute.untranslated(
          key: 'key',
          label: 'label',
          value: const StringValue('value'),
        ),
      ];
      expect(
        WalletPersonalizeOfferingAccepted(attributes),
        WalletPersonalizeOfferingAccepted(attributes),
      );
    });
  });

  group('WalletPersonalizeOfferingRejected', () {
    test('should support value comparisons', () {
      expect(
        WalletPersonalizeOfferingRejected(),
        WalletPersonalizeOfferingRejected(),
      );
    });
  });

  group('WalletPersonalizeRetryPressed', () {
    test('should support value comparisons', () {
      expect(
        WalletPersonalizeRetryPressed(),
        WalletPersonalizeRetryPressed(),
      );
    });
  });

  group('WalletPersonalizeBackPressed', () {
    test('should support value comparisons', () {
      expect(
        WalletPersonalizeBackPressed(),
        WalletPersonalizeBackPressed(),
      );
    });
  });

  group('WalletPersonalizePinConfirmed', () {
    test('should support value comparisons', () {
      expect(
        const WalletPersonalizePinConfirmed(TransferState.available),
        const WalletPersonalizePinConfirmed(TransferState.available),
      );
    });

    test('should be different when transferState is different', () {
      expect(
        const WalletPersonalizePinConfirmed(TransferState.available),
        isNot(const WalletPersonalizePinConfirmed(TransferState.unavailable)),
      );
    });
  });
}
