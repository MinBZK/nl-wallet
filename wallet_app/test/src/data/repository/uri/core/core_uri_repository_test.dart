import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/src/data/repository/uri/core/core_uri_repository.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/feature/disclosure/argument/disclosure_screen_argument.dart';
import 'package:wallet/src/feature/issuance/argument/issuance_screen_argument.dart';
import 'package:wallet_core/core.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockTypedWalletCore mockWalletCore;
  late CoreUriRepository uriRepository;

  setUp(() {
    mockWalletCore = MockTypedWalletCore();
    uriRepository = CoreUriRepository(mockWalletCore);
  });

  test('should result in a DisclosureNavigationRequest for a Disclosure uri', () async {
    const testUri = 'https://disclosure.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.Disclosure);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(
      result,
      NavigationRequest.disclosure(argument: const DisclosureScreenArgument(type: .remote(testUri, isQrCode: false))),
    );
  });

  test('should result in a PidIssuanceNavigationRequest for a Pid Issuance uri', () async {
    const testUri = 'https://pid_issuance.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PidIssuance);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(result, NavigationRequest.pidIssuance(testUri));
  });

  test('should result in an IssuanceNavigationRequest for a Disclosure based issuance uri', () async {
    const testUri = 'https://disclosure_based_issuance.org';
    when(
      mockWalletCore.identifyUri(testUri),
    ).thenAnswer((realInvocation) async => IdentifyUriResult.DisclosureBasedIssuance);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(
      result,
      NavigationRequest.issuance(
        argument: const IssuanceScreenArgument(uri: testUri, isQrCode: false, issuanceType: .disclosureBasedIssuance),
      ),
    );
  });

  test('should result in a PidRenewalNavigationRequest for a Pid Renewal uri', () async {
    const testUri = 'https://pid_renewal.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PidRenewal);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(result, NavigationRequest.pidRenewal(testUri));
  });

  test('should result in a PinRecoveryNavigationRequest for a Pin Recovery uri', () async {
    const testUri = 'https://pin_recovery.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.PinRecovery);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(result, NavigationRequest.pinRecovery(testUri));
  });

  test('should result in a WalletTransferSourceNavigationRequest for a Transfer uri', () async {
    const testUri = 'https://transfer.org';
    when(mockWalletCore.identifyUri(testUri)).thenAnswer((realInvocation) async => IdentifyUriResult.Transfer);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(result, NavigationRequest.walletTransferSource(testUri));
  });

  test('should result in an IssuanceNavigationRequest for a Credential Offer uri', () async {
    const testUri = 'https://credential_offer.org';
    when(
      mockWalletCore.identifyUri(testUri),
    ).thenAnswer((realInvocation) async => IdentifyUriResult.CredentialOffer);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(
      result,
      NavigationRequest.issuance(
        argument: const IssuanceScreenArgument(uri: testUri, isQrCode: false, issuanceType: .credentialOffer),
      ),
    );
  });

  test('should result in a continueIssuance NavigationRequest for a Generic Issuance uri', () async {
    const testUri = 'https://generic_issuance.org';
    when(
      mockWalletCore.identifyUri(testUri),
    ).thenAnswer((realInvocation) async => IdentifyUriResult.GenericIssuance);
    final result = await uriRepository.processUri(Uri.parse(testUri));

    expect(
      result,
      NavigationRequest.continueIssuance(
        argument: const IssuanceScreenArgument(uri: testUri, isQrCode: false, issuanceType: .authorizationCallback),
      ),
    );
  });
}
