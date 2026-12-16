import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/configuration/configuration_repository.dart';
import 'package:wallet/src/domain/model/configuration/flutter_app_configuration.dart';
import 'package:wallet/src/domain/model/pid/pid_attestation.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/version/get_version_string_usecase.dart';
import 'package:wallet/src/feature/common/sheet/error_details_sheet.dart';
import 'package:wallet/src/feature/common/widget/version/application_error_text.dart';
import 'package:wallet/src/feature/common/widget/version/config_version_text.dart';
import 'package:wallet/src/feature/common/widget/version/os_version_text.dart';
import 'package:wallet/src/feature/common/widget/version/string_version_text.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mocks.dart';
import '../../../test_util/golden_utils.dart';

const kGoldenSize = Size(350, 300);

void main() {
  late MockConfigurationRepository configurationRepository;
  late MockGetVersionStringUseCase getVersionStringUseCase;

  setUp(() {
    getVersionStringUseCase = MockGetVersionStringUseCase();
    when(getVersionStringUseCase.invoke()).thenAnswer((_) async => const Result.success('1.0'));
    configurationRepository = MockConfigurationRepository();
    when(configurationRepository.observeAppConfiguration).thenAnswer(
      (_) => Stream.value(
        const FlutterAppConfiguration(
          idleLockTimeout: Duration.zero,
          idleWarningTimeout: Duration.zero,
          backgroundLockTimeout: Duration.zero,
          staticAssetsBaseUrl: 'https://example.com/',
          pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
          maintenanceWindow: null,
          version: '1337',
          environment: 'test',
        ),
      ),
    );
  });

  group('goldens', () {
    testGoldens(
      'ErrorDetailsSheet light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ErrorDetailsSheet()
              .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
              .withDependency<ConfigurationRepository>((c) => configurationRepository),
          surfaceSize: kGoldenSize,
        );
        await tester.pumpAndSettle();

        await screenMatchesGolden('error_details_sheet/default.light');
      },
    );

    testGoldens(
      'with application error light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          ErrorDetailsSheet(
                error: GenericError(
                  'Raw error message',
                  sourceError: Exception('Some exception message'),
                ),
              )
              .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
              .withDependency<ConfigurationRepository>((c) => configurationRepository),
          surfaceSize: const Size(350, 320),
        );
        await tester.pumpAndSettle();

        await screenMatchesGolden('error_details_sheet/application_error.light');
      },
    );

    testGoldens(
      'with technical error details light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ErrorDetailsSheet(
                error: GenericError(
                  'Raw error message',
                  sourceError: CoreGenericError('Something went wrong in core', data: {'key': 'value'}),
                ),
                showTechnicalDetails: true,
              )
              .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
              .withDependency<ConfigurationRepository>((c) => configurationRepository),
          surfaceSize: const Size(350, 420),
        );
        await tester.pumpAndSettle();

        await screenMatchesGolden('error_details_sheet/technical_error_details.light');
      },
    );

    testGoldens(
      'ErrorDetailsSheet dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ErrorDetailsSheet()
              .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
              .withDependency<ConfigurationRepository>((c) => configurationRepository),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await tester.pumpAndSettle();

        await screenMatchesGolden('error_details_sheet/default.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the version widgets', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ErrorDetailsSheet()
            .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
            .withDependency<ConfigurationRepository>((c) => configurationRepository),
      );

      // Validate that the widget exists
      final stringVersionFinder = find.byType(StringVersionText);
      final osVersionFinder = find.byType(OsVersionText);
      final configVersionFinder = find.byType(ConfigVersionText);

      expect(stringVersionFinder, findsOneWidget);
      expect(osVersionFinder, findsOneWidget);
      expect(configVersionFinder, findsOneWidget);
    });

    testWidgets('should show technical error details when enabled', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ErrorDetailsSheet(
              error: GenericError(
                'Raw error message',
                sourceError: CoreGenericError('Something went wrong in core', data: {'key': 'value'}),
              ),
              showTechnicalDetails: true,
            )
            .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
            .withDependency<ConfigurationRepository>((c) => configurationRepository),
      );

      expect(find.byType(ApplicationErrorText), findsOneWidget);
      expect(find.textContaining('Something went wrong in core', findRichText: true), findsOneWidget);
      expect(find.textContaining('data: {key: value}', findRichText: true), findsOneWidget);
    });

    testWidgets('should hide technical error details when disabled', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ErrorDetailsSheet(
              error: GenericError(
                'Raw error message',
                sourceError: CoreGenericError('Something went wrong in core', data: {'key': 'value'}),
              ),
              showTechnicalDetails: false,
            )
            .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
            .withDependency<ConfigurationRepository>((c) => configurationRepository),
      );

      expect(find.byType(ApplicationErrorText), findsOneWidget);
      expect(find.textContaining('GenericError', findRichText: true), findsOneWidget);
      expect(find.textContaining('Something went wrong in core', findRichText: true), findsNothing);
      expect(find.textContaining('data: {key: value}', findRichText: true), findsNothing);
      expect(find.textContaining('(CoreGenericError)', findRichText: true), findsNothing);
    });

    testWidgets('should describe non-core source errors with their message', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ErrorDetailsSheet(
              error: GenericError('Raw error message', sourceError: Exception('Some exception message')),
              showTechnicalDetails: true,
            )
            .withDependency<GetVersionStringUseCase>((c) => getVersionStringUseCase)
            .withDependency<ConfigurationRepository>((c) => configurationRepository),
      );

      expect(find.textContaining('Some exception message', findRichText: true), findsOneWidget);
    });
  });
}
