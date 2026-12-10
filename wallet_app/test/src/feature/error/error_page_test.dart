import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/common/widget/button/primary_button.dart';
import 'package:wallet/src/feature/error/error_page.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ErrorPage.generic - retry light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.generic(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/generic_retry.light');
    });

    testGoldens('ErrorPage.generic - close light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.generic(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.close,
          ),
        ),
      );
      await screenMatchesGolden('page/generic_close.light');
    });

    testGoldens('ErrorPage.attestationFailed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const Builder(builder: ErrorPage.attestationFailed),
      );
      await screenMatchesGolden('page/attestation_failed.light');
    });

    testGoldens('ErrorPage.network light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.server(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/network.light');
    });

    testGoldens('ErrorPage.noInternet light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.noInternet(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/no_internet.light');
    });

    testGoldens('ErrorPage.sessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.sessionExpired(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/session_expired.light');
    });

    testGoldens('ErrorPage.preAuthorizedCodeExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.preAuthorizedCodeExpired(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.close,
          ),
        ),
      );
      await screenMatchesGolden('page/pre_authorized_code_expired.light');
    });

    testGoldens('ErrorPage.cancelledSession light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.cancelledSession(
            context,
            organizationName: 'Test Org',
            onPrimaryActionPressed: () {},
          ),
        ),
      );
      await screenMatchesGolden('page/cancelled_session.light');
    });

    testGoldens('ErrorPage.relyingParty light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.relyingParty(
            context,
            organizationName: 'Verifier X',
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/relying_party.light');
    });

    testGoldens('ErrorPage.relyingParty (for issuance) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.relyingParty(
            context,
            organizationName: 'Issuer Y',
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.close,
            useIssuanceStyle: true,
          ),
        ),
      );
      await screenMatchesGolden('page/relying_party.issuance.light');
    });

    testGoldens('ErrorPage.fromError - NetworkError (no internet) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.fromError(
            context,
            const NetworkError(hasInternet: false, sourceError: 'error'),
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
      );
      await screenMatchesGolden('page/from_error_no_internet.light');
    });

    testGoldens('ErrorPage dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.generic(
            context,
            onPrimaryActionPressed: () {},
            style: ErrorCtaStyle.retry,
          ),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('page/generic_retry.dark.landscape');
    });
  });

  group('interactions', () {
    testWidgets('should trigger the callback from the primary action button', (tester) async {
      bool pressed = false;
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => ErrorPage.generic(
            context,
            onPrimaryActionPressed: () => pressed = true,
            style: ErrorCtaStyle.retry,
          ),
        ),
      );

      await tester.tap(find.byType(PrimaryButton));

      expect(pressed, isTrue);
    });

    testWidgets('should navigate to contactRoute from the help desk button on attestationFailed', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const Builder(builder: ErrorPage.attestationFailed));
      final l10n = await TestUtils.englishLocalizations;

      await tester.tap(find.text(l10n.errorScreenAttestationFailedHelpdeskCta, findRichText: true));
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.contactRoute), findsOneWidget);
    });
  });

  group('fromError', () {
    testWidgets('should map GenericError to ErrorPage.generic', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const GenericError('msg', sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.generic(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            expect(page.illustration, expected.illustration);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map NetworkError(hasInternet: true) to ErrorPage.server', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const NetworkError(hasInternet: true, sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.server(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map NetworkError(hasInternet: false) to ErrorPage.noInternet', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const NetworkError(hasInternet: false, sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.noInternet(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map SessionError(state: expired) to ErrorPage.sessionExpired', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const SessionError(state: SessionState.expired, sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.sessionExpired(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map SessionError(state: cancelled) to ErrorPage.cancelledSession', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const SessionError(state: SessionState.cancelled, sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
              organizationName: 'Org',
            );
            final expected = ErrorPage.cancelledSession(
              context,
              style: ErrorCtaStyle.retry,
              organizationName: 'Org',
            );
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map PreAuthorizedCodeExpiredError to ErrorPage.preAuthorizedCodeExpired', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const PreAuthorizedCodeExpiredError(sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.close,
            );
            final expected = ErrorPage.preAuthorizedCodeExpired(context, style: ErrorCtaStyle.close);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            expect(page.illustration, expected.illustration);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map RelyingPartyError to ErrorPage.relyingParty', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const RelyingPartyError(sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.relyingParty(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map RelyingPartyError with organizationName to ErrorPage.relyingParty', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            const orgName = 'Test Organization';
            final error = const RelyingPartyError(
              sourceError: 'error',
              organizationName: orgName,
            );
            final page = ErrorPage.fromError(
              context,
              error,
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.relyingParty(
              context,
              style: ErrorCtaStyle.retry,
              organizationName: orgName,
            );
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map HardwareUnsupportedError to ErrorPage.deviceIncompatible', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const HardwareUnsupportedError(sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.deviceIncompatible(context);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map AttestationFailedError to ErrorPage.attestationFailed', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const AttestationFailedError(sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.attestationFailed(context);
            expect(page.title, expected.title);
            expect(page.description, expected.description);
            return const SizedBox.shrink();
          },
        ),
      );
    });

    testWidgets('should map unknown error to ErrorPage.generic (default case)', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final page = ErrorPage.fromError(
              context,
              const ExternalScannerError(sourceError: 'error'),
              onPrimaryActionPressed: () {},
              style: ErrorCtaStyle.retry,
            );
            final expected = ErrorPage.generic(context, style: ErrorCtaStyle.retry);
            expect(page.title, expected.title);
            return const SizedBox.shrink();
          },
        ),
      );
    });
  });
}
