import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_enrolled_biometrics_usecase.dart';
import 'package:wallet/src/util/helper/onboarding_helper.dart';

import '../../mocks/wallet_mocks.dart';

void main() {
  Future<GetEnrolledBiometricsUseCase> buildBiometricsUseCase(Biometrics biometricsResult) async {
    // Configure the (mock) usecase
    final getEnrolledBiometricsUseCase = MockGetEnrolledBiometricsUseCase();
    when(getEnrolledBiometricsUseCase.invoke()).thenAnswer((_) async => biometricsResult);
    return getEnrolledBiometricsUseCase;
  }

  // Reset value for each test
  setUp(() => OnboardingHelper.initWithValue(0));

  testWidgets('should set totalSetupSteps to 12 on init when biometrics are available', (tester) async {
    final useCaseFace = await buildBiometricsUseCase(Biometrics.face);
    await OnboardingHelper.init(useCaseFace);

    expect(OnboardingHelper.totalSteps, 12);

    final useCaseFingerprint = await buildBiometricsUseCase(Biometrics.fingerprint);
    await OnboardingHelper.init(useCaseFingerprint);
    expect(OnboardingHelper.totalSteps, 12);

    final useCaseSome = await buildBiometricsUseCase(Biometrics.some);
    await OnboardingHelper.init(useCaseSome);
    expect(OnboardingHelper.totalSteps, 12);
  });

  testWidgets('should set totalSetupSteps to 11 on init when biometrics are not available', (tester) async {
    final context = await buildBiometricsUseCase(Biometrics.none);
    await OnboardingHelper.init(context);

    expect(OnboardingHelper.totalSteps, 11);
  });

  test('should set totalSetupSteps to the test value on initWithValue', () {
    // This bypasses platform/Biometrics checks for easier testing
    OnboardingHelper.initWithValue(42);
    expect(OnboardingHelper.totalSteps, 42);
  });
}
