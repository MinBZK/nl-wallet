import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/configuration/flutter_app_configuration.dart';
import 'package:wallet/src/domain/model/pid/pid_attestation.dart';
import 'package:wallet/src/feature/common/widget/flutter_app_configuration_provider.dart';

void main() {
  const defaultMockConfig = FlutterAppConfiguration(
    idleWarningTimeout: Duration(seconds: 7),
    idleLockTimeout: Duration(seconds: 10),
    backgroundLockTimeout: Duration(seconds: 20),
    staticAssetsBaseUrl: 'https://example.com/',
    pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
    maintenanceWindow: null,
    version: '0',
    environment: 'test',
  );

  group('hashCode', () {
    test('should have a matching hashCode', () {
      const sameAsDefaultConfig = FlutterAppConfiguration(
        idleWarningTimeout: Duration(seconds: 7),
        idleLockTimeout: Duration(seconds: 10),
        backgroundLockTimeout: Duration(seconds: 20),
        staticAssetsBaseUrl: 'https://example.com/',
        pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: '0',
        environment: 'test',
      );

      expect(defaultMockConfig.hashCode, sameAsDefaultConfig.hashCode);
    });

    test('should not have a matching hashCode', () {
      final otherWarning = FlutterAppConfiguration(
        idleWarningTimeout: const Duration(hours: 1337),
        idleLockTimeout: defaultMockConfig.idleLockTimeout,
        backgroundLockTimeout: defaultMockConfig.backgroundLockTimeout,
        staticAssetsBaseUrl: defaultMockConfig.staticAssetsBaseUrl,
        pidAttestations: [const PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: defaultMockConfig.version,
        environment: defaultMockConfig.environment,
      );
      final otherIdle = FlutterAppConfiguration(
        idleWarningTimeout: defaultMockConfig.idleWarningTimeout,
        idleLockTimeout: const Duration(hours: 1337),
        backgroundLockTimeout: defaultMockConfig.backgroundLockTimeout,
        staticAssetsBaseUrl: defaultMockConfig.staticAssetsBaseUrl,
        pidAttestations: [const PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: defaultMockConfig.version,
        environment: defaultMockConfig.environment,
      );
      final otherBackground = FlutterAppConfiguration(
        idleWarningTimeout: defaultMockConfig.idleWarningTimeout,
        idleLockTimeout: defaultMockConfig.idleLockTimeout,
        backgroundLockTimeout: const Duration(hours: 1337),
        staticAssetsBaseUrl: defaultMockConfig.staticAssetsBaseUrl,
        pidAttestations: [const PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: defaultMockConfig.version,
        environment: defaultMockConfig.environment,
      );
      final otherStaticAssetsBaseUrlPrefix = FlutterAppConfiguration(
        idleWarningTimeout: defaultMockConfig.idleWarningTimeout,
        idleLockTimeout: defaultMockConfig.idleLockTimeout,
        backgroundLockTimeout: defaultMockConfig.backgroundLockTimeout,
        staticAssetsBaseUrl: 'https://other.example.com/',
        pidAttestations: [const PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: defaultMockConfig.version,
        environment: defaultMockConfig.environment,
      );
      final otherVersion = FlutterAppConfiguration(
        idleWarningTimeout: defaultMockConfig.idleWarningTimeout,
        idleLockTimeout: defaultMockConfig.idleLockTimeout,
        backgroundLockTimeout: defaultMockConfig.backgroundLockTimeout,
        staticAssetsBaseUrl: defaultMockConfig.staticAssetsBaseUrl,
        pidAttestations: [const PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
        maintenanceWindow: null,
        version: '1337',
        environment: defaultMockConfig.environment,
      );

      expect(defaultMockConfig.hashCode == otherWarning.hashCode, isFalse);
      expect(defaultMockConfig.hashCode == otherIdle.hashCode, isFalse);
      expect(defaultMockConfig.hashCode == otherBackground.hashCode, isFalse);
      expect(defaultMockConfig.hashCode == otherStaticAssetsBaseUrlPrefix.hashCode, isFalse);
      expect(defaultMockConfig.hashCode == otherVersion.hashCode, isFalse);
    });
  });

  testWidgets(
    'should call the builder when a config is available',
    (tester) async {
      bool called = false;
      await tester.pumpWidget(
        FlutterAppConfigurationProvider(
          configProvider: const Stream.empty(),
          defaultConfig: defaultMockConfig,
          builder: (config) {
            called = true;
            return const SizedBox.shrink();
          },
        ),
      );

      expect(called, true);
    },
  );

  testWidgets('should call the builder when a config is available', (tester) async {
    const expectedConfig = FlutterAppConfiguration(
      idleWarningTimeout: Duration(seconds: 7),
      idleLockTimeout: Duration(seconds: 8),
      backgroundLockTimeout: Duration(seconds: 5),
      staticAssetsBaseUrl: 'https://example.com/',
      pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
      maintenanceWindow: null,
      version: '0',
      environment: 'test',
    );
    late FlutterAppConfiguration receivedConfig;
    await tester.pumpWidget(
      FlutterAppConfigurationProvider(
        configProvider: Stream.value(expectedConfig),
        defaultConfig: defaultMockConfig,
        builder: (config) {
          receivedConfig = config;
          return const SizedBox.shrink();
        },
      ),
    );

    // Make sure stream is processed
    await tester.pumpAndSettle();

    expect(receivedConfig, expectedConfig);
  });
}
