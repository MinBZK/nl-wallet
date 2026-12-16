import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/disclosure/disclose_card_request.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_session_type.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/disclosure/bloc/disclosure_bloc.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  final mockApplicationError = const GenericError('test', sourceError: 'test');
  final mockOrganization = WalletMockData.organization;
  final mockLocalizedText = 'Localized Text'.untranslated;
  final mockCardRequests = <DiscloseCardRequest>[];
  final mockMissingAttributes = <MissingAttribute>[];

  test('should have the correct default FlowProgress for DisclosureInitial', () {
    const state = DisclosureInitial();
    expect(state.stepperProgress, isNull);
  });

  test('should have the correct FlowProgress for DisclosureLoadInProgress', () {
    const progress = FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps);
    const state = DisclosureLoadInProgress(progress);

    expect(state.stepperProgress, progress);
  });

  test('should have the correct FlowProgress for DisclosureCheckUrl', () {
    const state = DisclosureCheckUrl();
    expect(
      state.stepperProgress,
      const FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps),
    );
  });

  group('DisclosureCheckOrganizationForLogin FlowProgress', () {
    test('should be correct for same device flow', () {
      final state = DisclosureCheckOrganizationForLogin(
        relyingParty: mockOrganization,
        sessionType: DisclosureSessionType.sameDevice,
        cardRequests: mockCardRequests,
        sharedDataWithOrganizationBefore: false,
      );
      expect(state.stepperProgress, const FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps));
    });

    test('should be correct for cross device flow', () {
      final state = DisclosureCheckOrganizationForLogin(
        relyingParty: mockOrganization,
        sessionType: DisclosureSessionType.crossDevice,
        cardRequests: mockCardRequests,
        sharedDataWithOrganizationBefore: false,
      );
      expect(
        state.stepperProgress,
        const FlowProgress(currentStep: 2, totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps),
      );
    });
  });

  group('DisclosureMissingAttributes FlowProgress', () {
    test('should be correct for same device flow', () {
      final state = DisclosureMissingAttributes(
        relyingParty: mockOrganization,
        missingAttributes: mockMissingAttributes,
        isCrossDevice: false,
      );
      expect(state.stepperProgress, const FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps));
    });

    test('should be correct for cross device flow', () {
      final state = DisclosureMissingAttributes(
        relyingParty: mockOrganization,
        missingAttributes: mockMissingAttributes,
        isCrossDevice: true,
      );
      expect(
        state.stepperProgress,
        const FlowProgress(currentStep: 2, totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps),
      );
    });
  });

  group('DisclosureConfirmDataAttributes FlowProgress', () {
    test('should be correct for same device flow', () {
      final state = DisclosureConfirmDataAttributes(
        relyingParty: mockOrganization,
        requestPurpose: mockLocalizedText,
        cardRequests: mockCardRequests,
        sessionType: DisclosureSessionType.sameDevice,
      );
      expect(state.stepperProgress, const FlowProgress(currentStep: 1, totalSteps: kDisclosureSteps));
    });

    test('should be correct for cross device flow', () {
      final state = DisclosureConfirmDataAttributes(
        relyingParty: mockOrganization,
        requestPurpose: mockLocalizedText,
        cardRequests: mockCardRequests,
        sessionType: DisclosureSessionType.crossDevice,
      );
      expect(
        state.stepperProgress,
        const FlowProgress(currentStep: 2, totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps),
      );
    });
  });

  group('DisclosureConfirmPin FlowProgress', () {
    test('should be correct for same device flow', () {
      final state = DisclosureConfirmPin(
        relyingParty: mockOrganization,
        isCrossDevice: false,
        selectedIndices: [0],
      );
      expect(state.stepperProgress, const FlowProgress(currentStep: 2, totalSteps: kDisclosureSteps));
    });

    test('should be correct for cross device flow', () {
      final state = DisclosureConfirmPin(
        relyingParty: mockOrganization,
        isCrossDevice: true,
        selectedIndices: [0],
      );
      expect(
        state.stepperProgress,
        const FlowProgress(
          currentStep: 2 + kExtraCrossDeviceSteps,
          totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps,
        ),
      );
    });
  });

  group('DisclosureSuccess FlowProgress', () {
    test('should be correct for same device flow', () {
      final state = DisclosureSuccess(
        relyingParty: mockOrganization,
        isCrossDevice: false,
      );
      expect(state.stepperProgress, const FlowProgress(currentStep: kDisclosureSteps, totalSteps: kDisclosureSteps));
    });

    test('should be correct for cross device flow', () {
      final state = DisclosureSuccess(
        relyingParty: mockOrganization,
        isCrossDevice: true,
      );
      expect(
        state.stepperProgress,
        const FlowProgress(
          currentStep: kDisclosureSteps + kExtraCrossDeviceSteps,
          totalSteps: kDisclosureSteps + kExtraCrossDeviceSteps,
        ),
      );
    });
  });

  test('should have the correct FlowProgress for DisclosureStopped', () {
    final state = DisclosureStopped(organization: mockOrganization);
    expect(state.stepperProgress, isNull);
  });

  test('should have the correct FlowProgress for DisclosureLeftFeedback', () {
    const state = DisclosureLeftFeedback();
    expect(state.stepperProgress, isNull);
  });

  group('Disclosure ErrorStates', () {
    test('should have the correct default FlowProgress for DisclosureExternalScannerError', () {
      final state = DisclosureExternalScannerError(error: mockApplicationError);
      expect(state.stepperProgress, isNull);
    });

    test('should have the correct default FlowProgress for DisclosureGenericError', () {
      final state = DisclosureError(error: mockApplicationError);
      expect(state.stepperProgress, isNull);
    });

    test('should have the correct default FlowProgress for DisclosureSessionExpired', () {
      final state = DisclosureSessionExpired(error: mockApplicationError, isCrossDevice: false, canRetry: false);
      expect(state.stepperProgress, isNull);
    });
  });
}
