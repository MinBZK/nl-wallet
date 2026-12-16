import 'dart:convert';

import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/environment.dart';
import 'package:wallet/src/data/repository/qr/core/core_qr_repository.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/domain/model/qr/edi_qr_code.dart';
import 'package:wallet/src/feature/disclosure/argument/disclosure_screen_argument.dart';
import 'package:wallet/src/feature/issuance/argument/issuance_screen_argument.dart';
import 'package:wallet/src/feature/recover_pin/argument/recover_pin_screen_argument.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late CoreQrRepository qrRepository;
  late MockTypedWalletCore mockWalletCore;

  setUp(() {
    mockWalletCore = MockTypedWalletCore();
    qrRepository = CoreQrRepository(mockWalletCore);
  });

  test('should result in a DisclosureNavigationRequest for a Disclosure QR code', () async {
    const testUri = 'https://disclosure.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.Disclosure);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(result.destination, WalletRoutes.disclosureRoute);
    expect(
      result.argument,
      const DisclosureScreenArgument(type: .remote(testUri, isQrCode: true)),
      reason: 'The original uri should be passed to the correct screen as an argument',
    );
  });

  test('should result in a PidIssuanceNavigationRequest for a Pid Issuance QR code', () async {
    const testUri = 'https://pid_issuance.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PidIssuance);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(result.destination, WalletRoutes.walletPersonalizeRoute);
    expect(
      result.argument,
      testUri,
      reason: 'The original uri should be passed to the correct screen as an argument',
    );
  });

  test('should result in a PidRenewalNavigationRequest for a Pid Renewal QR code', () async {
    const testUri = 'https://pid_renewal.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PidRenewal);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(result, NavigationRequest.pidRenewal(testUri));
    expect(
      result.argument,
      testUri,
      reason: 'The original uri should be passed to the correct screen as an argument',
    );
  });

  test('should result in a PinRecoveryNavigationRequest for a Pin Recovery QR code', () async {
    const testUri = 'https://pin_recovery.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PinRecovery);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(result, NavigationRequest.pinRecovery(testUri));
    expect(
      result.argument,
      const RecoverPinScreenArgument(uri: testUri),
      reason: 'The original uri should be passed to the correct screen as an argument',
    );
  });

  test(
    'should result in a DisclosureBasedIssuance NavigationRequest for a Disclosure Based Issuance QR code',
    () async {
      const testUri = 'https://dbi.org';
      when(
        mockWalletCore.identifyUri(testUri),
      ).thenAnswer((realInvocation) async => IdentifyUriResult.DisclosureBasedIssuance);
      final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

      expect(
        result,
        NavigationRequest.issuance(
          argument: const IssuanceScreenArgument(
            uri: testUri,
            isQrCode: true,
            issuanceType: .disclosureBasedIssuance,
          ),
        ),
      );
      expect(
        result.argument,
        const IssuanceScreenArgument(
          uri: testUri,
          isQrCode: true,
          isRefreshFlow: false,
          mockSessionId: null,
          issuanceType: .disclosureBasedIssuance,
        ),
        reason: 'The IssuanceScreenArgument should contain the testUri and isQrCode=true flag',
      );
    },
  );

  test('should result in a TransferNavigationRequest for a Transfer QR code', () async {
    const testUri = 'https://transfer.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.Transfer);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(result, NavigationRequest.walletTransferSource(testUri));
    expect(
      result.argument,
      testUri,
      reason: 'The original uri should be passed to the correct screen as an argument',
    );
  });

  test('should result in an IssuanceNavigationRequest for a Credential Offer QR code', () async {
    const testUri = 'https://credential_offer.org';
    when(
      mockWalletCore.identifyUri(testUri),
    ).thenAnswer((realInvocation) async => IdentifyUriResult.CredentialOffer);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(
      result,
      NavigationRequest.issuance(
        argument: const IssuanceScreenArgument(uri: testUri, isQrCode: true, issuanceType: .credentialOffer),
      ),
    );
    expect(
      result.argument,
      const IssuanceScreenArgument(uri: testUri, isQrCode: true, issuanceType: .credentialOffer),
      reason: 'The IssuanceScreenArgument should contain the testUri and isQrCode=true flag',
    );
  });

  test('should result in a continueIssuance NavigationRequest for a Generic Issuance QR code', () async {
    const testUri = 'https://generic_issuance.org';
    when(
      mockWalletCore.identifyUri(testUri),
    ).thenAnswer((realInvocation) async => IdentifyUriResult.GenericIssuance);
    final result = await qrRepository.processBarcode(const Barcode(rawValue: testUri));

    expect(
      result,
      NavigationRequest.continueIssuance(
        argument: const IssuanceScreenArgument(uri: testUri, isQrCode: true, issuanceType: .authorizationCallback),
      ),
    );
    expect(
      result.argument,
      const IssuanceScreenArgument(uri: testUri, isQrCode: true, issuanceType: .authorizationCallback),
      reason: 'The IssuanceScreenArgument should contain the testUri and isQrCode=true flag',
    );
  });

  test('should still support a Legacy Barcode (on mock builds)', () async {
    /// Create the json of a legacy EdiQrCode, as embedded in the mock QR codes
    const legacyQrCode = EdiQrCode(id: 'OPEN_BANK_ACCOUNT', type: EdiQrType.disclosure);
    final legacyQrAsJson = jsonEncode(legacyQrCode);

    /// Wrap it in a Barcode object, which is how the actual scanner would pass it through to the core
    final legacyQrAsBarcode = Barcode(rawValue: legacyQrAsJson);

    final result = qrRepository.legacyQrToDeeplink(
      legacyQrAsBarcode,
      forceConversion: true /* force since non-mock builds would skip this */,
    );

    expect(
      result,
      'walletdebuginteraction://deeplink#%7B%22id%22:%22OPEN_BANK_ACCOUNT%22,%22type%22:%22verify%22%7D',
      reason: 'The EdiQrCode should now be formatted as a URI',
    );
  });

  test('should ignore a Legacy Barcode on non-mock builds', () async {
    expect(Environment.mockRepositories, isFalse, reason: 'test should be run with mock repositories disabled');

    /// Create the json of a legacy EdiQrCode, as embedded in the mock QR codes
    const legacyQrCode = EdiQrCode(id: 'OPEN_BANK_ACCOUNT', type: EdiQrType.disclosure);
    final legacyQrAsJson = jsonEncode(legacyQrCode);

    /// Wrap it in a Barcode object, which is how the actual scanner would pass it through to the core
    final legacyQrAsBarcode = Barcode(rawValue: legacyQrAsJson);

    final result = qrRepository.legacyQrToDeeplink(legacyQrAsBarcode);
    expect(
      result,
      isNull,
      reason:
          'When forceConversion is not set to true, no conversion of legacy urls should take place on non-mock builds.',
    );
  });
}
